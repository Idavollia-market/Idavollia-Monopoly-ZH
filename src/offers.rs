//! 当前决策的动作规格。客户端表单、服务端载荷检查和确定性兜底读取同一个选项集。

use crate::{catalog::*, economy::asset_name, state::*};
use plugin_sdk::abi::{AllowedAction, GameAction};
use serde_json::{Map, Value, json};

pub(crate) struct Field {
    pub key: &'static str,
    pub title: &'static str,
    pub options: Vec<(Money, String)>,
    pub min: Money,
    pub max: Money,
    pub example: Money,
}
impl Field {
    fn number(
        key: &'static str,
        title: &'static str,
        min: Money,
        max: Money,
        example: Money,
    ) -> Self {
        Self {
            key,
            title,
            options: vec![],
            min,
            max,
            example: example.clamp(min, max),
        }
    }
    fn options(key: &'static str, title: &'static str, options: Vec<(Money, String)>) -> Self {
        Self {
            key,
            title,
            example: options[0].0,
            options,
            min: 0,
            max: 0,
        }
    }
    fn schema(&self) -> Value {
        if self.options.is_empty() {
            json!({"type":"integer","title":self.title,"minimum":self.min,"maximum":self.max,"examples":[self.example]})
        } else {
            json!({"type":"integer","title":self.title,"oneOf":self.options.iter().map(|(v,title)|json!({"const":v,"title":title})).collect::<Vec<_>>()})
        }
    }
}
pub(crate) struct Offer {
    pub id: &'static str,
    pub label: String,
    pub fields: Vec<Field>,
}
impl Offer {
    fn new(id: &'static str, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            fields: vec![],
        }
    }
    fn with(mut self, field: Field) -> Self {
        self.fields.push(field);
        self
    }
    pub fn wire(&self) -> AllowedAction {
        let props: Map<String, Value> = self
            .fields
            .iter()
            .map(|f| (f.key.into(), f.schema()))
            .collect();
        AllowedAction {
            action_type: self.id.into(),
            label: self.label.clone(),
            payload_schema: json!({"type":"object","properties":props,"required":self.fields.iter().map(|f|f.key).collect::<Vec<_>>(),"additionalProperties":false}),
        }
    }
    pub fn accepts(&self, v: &Value) -> bool {
        let Some(obj) = v.as_object() else {
            return false;
        };
        obj.len() == self.fields.len()
            && self.fields.iter().all(|f| {
                obj.get(f.key).and_then(Value::as_i64).is_some_and(|n| {
                    if f.options.is_empty() {
                        (f.min..=f.max).contains(&n)
                    } else {
                        f.options.iter().any(|x| x.0 == n)
                    }
                })
            })
    }
    pub fn fallback(&self) -> GameAction {
        let payload = self
            .fields
            .iter()
            .map(|f| (f.key.into(), json!(f.example)))
            .collect::<Map<String, Value>>();
        GameAction {
            action_type: self.id.into(),
            payload: Value::Object(payload),
            client_req_id: None,
            expected_phase_seq: None,
        }
    }
}
fn add_cells(out: &mut Vec<Offer>, id: &'static str, label: &str, cells: Vec<usize>) {
    if !cells.is_empty() {
        out.push(
            Offer::new(id, label).with(Field::options(
                "asset",
                "资产",
                cells
                    .into_iter()
                    .map(|c| (c as Money, asset_name(c)))
                    .collect(),
            )),
        );
    }
}
impl Board {
    pub fn offers(&self) -> Vec<Offer> {
        let Some(p) = self.actor() else { return vec![] };
        let cash = self.people[p].cash;
        let mut out = vec![];
        match &self.stage {
            Stage::Setup => {
                let modes = vec![
                    (0, "经典局 · 最后一位未破产者胜".into()),
                    (1, "短局 · 第二位玩家破产时结算".into()),
                    (8, "约定 8 轮".into()),
                    (16, "约定 16 轮".into()),
                    (32, "约定 32 轮".into()),
                ];
                out.push(
                    Offer::new("start", "选择玩法").with(Field::options("mode", "玩法", modes)),
                );
            }
            Stage::Pawn(_) => {
                let choices = [
                    10, 4, 5, 9, 12, 15, 16, 17, 0, 1, 2, 3, 6, 7, 8, 11, 13, 14, 18,
                ]
                .into_iter()
                .filter(|&i| !self.people.iter().any(|v| v.token == Some(i)))
                .map(|i| (i as Money, TOKENS[i].into()))
                .collect();
                out.push(
                    Offer::new("pawn", "选择棋子").with(Field::options("token", "棋子", choices)),
                );
            }
            Stage::Roll => {
                out.push(Offer::new(
                    "roll",
                    if self.people[p].jail.is_some() {
                        "掷双骰尝试出狱"
                    } else {
                        "掷骰前进"
                    },
                ));
                if self.people[p].jail.is_some() {
                    if !self.people[p].passes.is_empty() {
                        add_cells(
                            &mut out,
                            "use_pass",
                            "使用出狱卡",
                            distinct(self.people[p].passes.iter().map(|&f| f as usize)),
                        );
                    }
                    if cash >= 50 {
                        out.push(Offer::new("bail", "付 50 保释，随后正常掷骰"));
                    }
                }
                self.bank_offers(p, &mut out, true);
            }
            Stage::End | Stage::Desk(_) => {
                self.build_offers(p, &mut out);
                if matches!(self.stage, Stage::End)
                    && let Some((seller, c, n)) = self.suggested_purchase(p)
                {
                    out.push(Offer::new(
                        "offer_set",
                        format!("向{}报价 {n} 收购{}", self.name(seller), NAMES[c]),
                    ));
                }
                out.push(if matches!(self.stage, Stage::End) {
                    Offer::new("end", "结束回合")
                } else {
                    Offer::new("close_desk", "办毕，交还回合")
                });
                self.bank_offers(p, &mut out, false);
            }
            Stage::Buy(c) => {
                let price = deed(*c).unwrap().price;
                if cash >= price {
                    out.push(Offer::new("buy", format!("以 {price} 买下{}", NAMES[*c])));
                }
                out.push(Offer::new("auction", "交银行公开拍卖"));
                self.bank_offers(p, &mut out, false);
            }
            Stage::Tax => {
                out.push(Offer::new("tax_fixed", "缴固定所得税 200"));
                out.push(Offer::new("tax_percent", "按总资产缴纳 10%"));
            }
            Stage::Debt { amount, .. } => {
                if cash >= *amount {
                    out.push(Offer::new("settle", "立即清偿欠款"));
                }
                if self.cash_if_liquidated(p) < *amount {
                    out.push(Offer::new("bankrupt", "宣告破产，向债权人移交资产"));
                }
                self.bank_offers(p, &mut out, false);
            }
            Stage::Auction(a) => {
                let min = a.high + 1;
                let target = match a.item {
                    Item::Land(c) => deed(c).unwrap().price,
                    Item::Building { hotel } => self
                        .sites(p, hotel)
                        .iter()
                        .map(|&c| deed(c).unwrap().building())
                        .max()
                        .unwrap_or(0),
                };
                let pass = || Offer::new("pass", "退出本次竞拍");
                if cash < min || a.high >= target {
                    out.push(pass());
                }
                if cash >= min {
                    let mut bid = Offer::new("bid", "提交公开出价")
                        .with(Field::number("price", "出价", min, cash, target));
                    if let Item::Building { hotel } = a.item {
                        let sites = self
                            .sites(p, hotel)
                            .into_iter()
                            .map(|c| (c as Money, NAMES[c].into()))
                            .collect();
                        bid = bid.with(Field::options("site", "建造地段", sites));
                    }
                    out.push(bid);
                }
                if cash >= min && a.high < target {
                    out.push(pass());
                }
            }
            Stage::Transfer { cell, .. } => {
                let principal = deed(*cell).unwrap().mortgage();
                let fee = interest(principal);
                if cash >= principal + fee {
                    out.push(Offer::new(
                        "lift_now",
                        format!("立即付 {} 解除抵押", principal + fee),
                    ));
                }
                out.push(Offer::new("keep", format!("保留抵押，支付利息 {fee}")));
            }
            Stage::Draft(d) => {
                out.push(Offer::new("cancel", "放弃草案"));
                let available = |q: Seat, picked: &Vec<usize>| {
                    let mut a = self.assets(q);
                    for x in picked {
                        if let Some(i) = a.iter().position(|v| v == x) {
                            a.remove(i);
                        }
                    }
                    distinct(a)
                };
                add_cells(
                    &mut out,
                    "give",
                    "加入我方交付资产",
                    available(d.from, &d.give),
                );
                add_cells(
                    &mut out,
                    "take",
                    "加入向对方索取的资产",
                    available(d.to, &d.take),
                );
                add_cells(&mut out, "ungive", "移除我方资产", distinct(d.give.clone()));
                add_cells(&mut out, "untake", "移除对方资产", distinct(d.take.clone()));
                if !d.give.is_empty() || !d.take.is_empty() {
                    out.push(Offer::new("propose", "送交对方确认").with(Field::number(
                        "cash",
                        "现金差额（正数付给对方，负数向对方收取）",
                        -2_147_483_647,
                        cash,
                        0,
                    )));
                }
            }
            Stage::Reply(d) => {
                let fair = d.give.is_empty()
                    && matches!(d.take.as_slice(),[c] if *c<CELLS && deed(*c).is_some_and(|land|d.cash>=land.price+land.price/2));
                let accepts = self.can_accept(d);
                if accepts && fair {
                    out.push(Offer::new("accept", "接受交易"));
                }
                out.push(Offer::new("decline", "拒绝交易"));
                if accepts && !fair {
                    out.push(Offer::new("accept", "接受交易"));
                }
            }
            Stage::Over | Stage::Busy => {}
        }
        out
    }
    fn build_offers(&self, p: Seat, out: &mut Vec<Offer>) {
        let (h, t) = self.stock();
        add_cells(
            out,
            "build",
            "增建房屋／升级旅馆",
            (0..CELLS)
                .filter(|&c| {
                    self.can_build(p, c)
                        && self.people[p].cash >= deed(c).unwrap().building()
                        && if self.lots[c].costs.len() == self.mode.houses() {
                            t > 0
                        } else {
                            h > 0
                        }
                })
                .collect(),
        );
    }
    fn bank_offers(&self, p: Seat, out: &mut Vec<Offer>, build: bool) {
        if build {
            self.build_offers(p, out);
        }
        let owned: Vec<_> = (0..CELLS)
            .filter(|&c| self.lots[c].owner == Some(p))
            .collect();
        add_cells(
            out,
            "sell",
            "半价拆除一层建筑",
            owned
                .iter()
                .copied()
                .filter(|&c| self.can_sell_one(p, c))
                .collect(),
        );
        add_cells(
            out,
            "sell_group",
            "半价出售一整组建筑",
            owned
                .iter()
                .copied()
                .filter(|&c| {
                    let g = self.group(c);
                    g.first() == Some(&c) && g.iter().any(|&i| !self.lots[i].costs.is_empty())
                })
                .collect(),
        );
        add_cells(
            out,
            "mortgage",
            "向银行抵押",
            owned
                .iter()
                .copied()
                .filter(|&c| !self.lots[c].mortgaged && self.unbuilt_group(c))
                .collect(),
        );
        if !matches!(self.stage, Stage::Debt { .. }) {
            add_cells(
                out,
                "redeem",
                "付本息赎回地契",
                owned
                    .iter()
                    .copied()
                    .filter(|&c| {
                        let n = deed(c).unwrap().mortgage();
                        self.lots[c].mortgaged && self.people[p].cash >= n + interest(n)
                    })
                    .collect(),
            );
        }
        let peers = || {
            self.people
                .iter()
                .enumerate()
                .filter(|(q, v)| *q != p && !v.out)
                .map(|(q, v)| (q as Money, v.seat.display_name.clone()))
                .collect::<Vec<_>>()
        };
        if self.lots.iter().any(|l| l.owner.is_some())
            || self.people.iter().any(|v| !v.passes.is_empty())
        {
            out.push(Offer::new("trade", "起草双边交易").with(Field::options(
                "seat",
                "交易对手",
                peers(),
            )));
        }
        if matches!(self.stage, Stage::End | Stage::Roll) {
            out.push(
                Offer::new("desk", "请其他席位办理银行业务").with(Field::options(
                    "seat",
                    "办理席位",
                    peers(),
                )),
            );
        }
    }
}
fn distinct(items: impl IntoIterator<Item = usize>) -> Vec<usize> {
    let mut a: Vec<_> = items.into_iter().collect();
    a.sort_unstable();
    a.dedup();
    a
}
