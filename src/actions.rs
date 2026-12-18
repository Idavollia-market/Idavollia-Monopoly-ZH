//! 玩家动作裁决。报价和地契只在对方确认后交割，所有入口先按权威阶段检查席位与载荷。

use crate::{catalog::*, state::*};
use plugin_sdk::{PluginRng, abi::*};
use serde_json::Value;

impl Board {
    pub fn check(&self, actor: &str, action: &GameAction) -> Result<(), &'static str> {
        let Some(p) = self.actor() else {
            return Err("对局已结束");
        };
        if self.people[p].seat.actor_id != actor {
            return Err("请等待自己的行动或响应时机");
        }
        let offers = self.offers();
        let spec = offers
            .iter()
            .find(|v| v.id == action.action_type)
            .ok_or("当前阶段、产权或资金不允许此动作")?;
        if !spec.accepts(&action.payload) {
            return Err("请使用当前可选的地段、席位和有效整数金额");
        }
        Ok(())
    }
    /// 先检查席位与载荷，再原子处理动作和后续强制结算。
    pub fn apply(
        &mut self,
        actor: &str,
        action: &GameAction,
        rng: &mut impl PluginRng,
    ) -> Result<Vec<NewEvent>, AbiError> {
        self.check(actor, action)
            .map_err(|msg| AbiError::new("illegal_action", msg))?;
        let p = self.actor().unwrap();
        let data = &action.payload;
        let id = action.action_type.as_str();
        let index = |key: &str| data[key].as_u64().expect("已校验枚举") as usize;
        let mut events = vec![];
        match id {
            "start" => {
                let m = match index("mode") {
                    0 => Mode::Classic,
                    1 => Mode::Short,
                    n => Mode::Timed(n as u32),
                };
                self.start_game(m, rng, &mut events);
            }
            "pawn" => {
                let token = index("token");
                self.people[p].token = Some(token);
                let q = (p + 1) % self.people.len();
                self.stage = if q == self.start {
                    Stage::Roll
                } else {
                    Stage::Pawn(q)
                };
                self.announce(
                    &mut events,
                    "pawn_chosen",
                    Some(p),
                    format!("{} 选择了{}。", self.name(p), TOKENS[token]),
                );
            }
            "roll" => self.roll(rng, &mut events),
            "end" => self.next_turn(&mut events),
            "bail" => {
                self.people[p].cash -= 50;
                self.people[p].jail = None;
                self.announce(
                    &mut events,
                    "bail_paid",
                    Some(p),
                    format!("{} 支付 50 保释。", self.name(p)),
                );
            }
            "use_pass" => {
                let face = index("asset") as u8;
                let held = &mut self.people[p].passes;
                held.remove(held.iter().position(|v| *v == face).unwrap());
                self.decks[usize::from(face >= 120)].push_back(face);
                self.people[p].jail = None;
                self.announce(
                    &mut events,
                    "pass_used",
                    Some(p),
                    format!("{} 使用出狱卡。", self.name(p)),
                );
            }
            "buy" | "auction" => {
                let Stage::Buy(c) = self.stage else {
                    unreachable!()
                };
                self.stage = Stage::Busy;
                if id == "buy" {
                    let price = deed(c).unwrap().price;
                    self.people[p].cash -= price;
                    self.lots[c].owner = Some(p);
                    self.announce(
                        &mut events,
                        "title_bought",
                        Some(p),
                        format!("{} 以 {price} 买下{}。", self.name(p), NAMES[c]),
                    );
                    events.last_mut().unwrap().payload["cell"] = c.into();
                } else {
                    self.schedule([Task::Auction(Item::Land(c))]);
                    self.announce(
                        &mut events,
                        "auction_open",
                        Some(p),
                        format!("银行公开拍卖{}。", NAMES[c]),
                    );
                }
            }
            "tax_fixed" | "tax_percent" => {
                let due = if id == "tax_fixed" {
                    200
                } else {
                    interest(self.worth(p, true))
                };
                self.stage = Stage::Busy;
                self.schedule([Task::Pay(p, None, due)]);
            }
            "bid" | "pass" => {
                let Stage::Auction(a) = self.stage.clone() else {
                    unreachable!()
                };
                let bid = data["price"].as_i64().map(|n| {
                    (
                        n,
                        data.get("site").and_then(Value::as_u64).map(|n| n as usize),
                    )
                });
                self.auction_step(a, bid, &mut events);
            }
            "build" => self.buy_building(p, index("asset"), &mut events),
            "sell" | "sell_group" => {
                self.sell_buildings(p, index("asset"), id == "sell_group", &mut events)
            }
            "mortgage" | "redeem" => {
                let c = index("asset");
                let principal = deed(c).unwrap().mortgage();
                let take = id == "mortgage";
                self.lots[c].mortgaged = take;
                self.people[p].cash += if take {
                    principal
                } else {
                    -principal - interest(principal)
                };
                self.announce(
                    &mut events,
                    "mortgage_changed",
                    Some(p),
                    format!(
                        "{} {}{}。",
                        self.name(p),
                        if take { "抵押了" } else { "赎回了" },
                        NAMES[c]
                    ),
                );
            }
            "bankrupt" | "settle" => {
                let Stage::Debt { from, to, amount } = self.stage else {
                    unreachable!()
                };
                if id == "bankrupt" {
                    self.bankrupt(from, to, &mut events);
                } else {
                    self.stage = Stage::Busy;
                    self.schedule([Task::Pay(from, to, amount)]);
                }
            }
            "lift_now" | "keep" => {
                let Stage::Transfer { cell, .. } = self.stage else {
                    unreachable!()
                };
                let principal = deed(cell).unwrap().mortgage();
                let lift = id == "lift_now";
                self.lots[cell].mortgaged = !lift;
                self.stage = Stage::Busy;
                self.schedule([Task::Pay(
                    p,
                    None,
                    interest(principal) + if lift { principal } else { 0 },
                )]);
            }
            "offer_set" => {
                let (to, cell, cost) = self.suggested_purchase(p).unwrap();
                self.suggested_this_turn = true;
                self.schedule([Task::Resume(self.stage.clone())]);
                self.stage = Stage::Reply(Deal {
                    from: p,
                    to,
                    give: vec![],
                    take: vec![cell],
                    cash: cost,
                });
            }
            "desk" | "trade" => {
                let q = index("seat");
                self.schedule([Task::Resume(self.stage.clone())]);
                self.stage = if id == "desk" {
                    Stage::Desk(q)
                } else {
                    Stage::Draft(Deal {
                        from: p,
                        to: q,
                        give: vec![],
                        take: vec![],
                        cash: 0,
                    })
                };
            }
            "close_desk" | "cancel" | "decline" => self.stage = Stage::Busy,
            "give" | "take" | "ungive" | "untake" => {
                let Stage::Draft(d) = &mut self.stage else {
                    unreachable!()
                };
                let n = index("asset");
                let side = if matches!(id, "give" | "ungive") {
                    &mut d.give
                } else {
                    &mut d.take
                };
                if matches!(id, "give" | "take") {
                    side.push(n);
                } else {
                    side.remove(side.iter().position(|x| *x == n).unwrap());
                }
            }
            "propose" => {
                let Stage::Draft(mut d) = self.stage.clone() else {
                    unreachable!()
                };
                d.cash = data["cash"].as_i64().unwrap();
                self.stage = Stage::Reply(d);
            }
            "accept" => {
                let Stage::Reply(d) = self.stage.clone() else {
                    unreachable!()
                };
                self.accept(d, &mut events);
            }
            _ => unreachable!("动作必须有对应的裁决"),
        }
        if let Stage::Debt { from, to, amount } = self.stage
            && self.people[from].cash >= amount
        {
            self.stage = Stage::Busy;
            self.schedule([Task::Pay(from, to, amount)]);
        }
        self.resolve(&mut events);
        Ok(events)
    }
}
