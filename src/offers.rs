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
            json!({"title":self.title,"oneOf":self.options.iter().map(|(v,title)|json!({"const":v,"title":title})).collect::<Vec<_>>()})
        }
    }
}
pub(crate) struct Offer {
    pub id: &'static str,
    pub label: String,
    pub fields: Vec<Field>,
    example: Option<Value>,
}
impl Offer {
    fn new(id: &'static str, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            fields: vec![],
            example: None,
        }
    }
    fn with(mut self, field: Field) -> Self {
        self.fields.push(field);
        self
    }
    pub fn wire(&self) -> AllowedAction {
        let mut props: Map<String, Value> = self
            .fields
            .iter()
            .map(|f| (f.key.into(), f.schema()))
            .collect();
        // 标准浮条也能直接输入多个地名，面板则按选中的卡片生成相同清单。
        if matches!(self.id, "trade" | "counter") {
            for (key, title) in [
                ("give", "给出（名称用、分隔）"),
                ("take", "索取（名称用、分隔）"),
            ] {
                props.insert(
                    key.into(),
                    json!({"type":"string","title":title,"maxLength":512}),
                );
            }
        }
        let mut schema = json!({"type":"object","properties":props,"required":self.fields.iter().map(|f|f.key).collect::<Vec<_>>(),"additionalProperties":false});
        if let Some(example) = &self.example {
            schema["examples"] = json!([example]);
        }
        AllowedAction {
            action_type: self.id.into(),
            label: self.label.clone(),
            payload_schema: schema,
        }
    }
    pub fn accepts(&self, v: &Value) -> bool {
        let Some(obj) = v.as_object() else {
            return false;
        };
        obj.keys().all(|key| {
            self.fields.iter().any(|f| f.key == key)
                || (matches!(self.id, "trade" | "counter")
                    && matches!(key.as_str(), "give" | "take"))
        }) && self.fields.iter().all(|f| {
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
        let payload = self.example.clone().unwrap_or_else(|| {
            Value::Object(
                self.fields
                    .iter()
                    .map(|f| (f.key.into(), json!(f.example)))
                    .collect(),
            )
        });
        GameAction {
            action_type: self.id.into(),
            payload,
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
    pub fn fallback_action(&self) -> Option<GameAction> {
        self.offers().first().map(Offer::fallback)
    }
    pub fn offers(&self) -> Vec<Offer> {
        let Some(p) = self.actor() else { return vec![] };
        let cash = self.people[p].cash;
        let mut out = vec![];
        match &self.stage {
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
            Stage::Reply(d) => {
                let fair = d.give.is_empty()
                    && matches!(d.take.as_slice(),[c] if *c<CELLS && deed(*c).is_some_and(|land|d.cash>=land.price+land.price/2));
                let accepts = self.can_accept(d);
                if accepts && fair {
                    out.push(Offer::new("accept", "接受交易"));
                }
                out.push(Offer::new("decline", "拒绝交易"));
                if d.counters < MAX_COUNTERS {
                    out.push(self.trade_offer(p, Some(d.from)));
                }
                if accepts && !fair {
                    out.push(Offer::new("accept", "接受交易"));
                }
            }
            Stage::Over | Stage::Busy => {}
        }
        out
    }
    fn trade_offer(&self, p: Seat, counterparty: Option<Seat>) -> Offer {
        let peers = self
            .people
            .iter()
            .enumerate()
            .filter(|(q, v)| *q != p && !v.out && counterparty.is_none_or(|other| *q == other))
            .map(|(q, v)| (q as Money, v.seat.display_name.clone()))
            .collect();
        let offer = if counterparty.is_some() {
            Offer::new("counter", "还价")
        } else {
            Offer::new("trade", "发起交易")
        };
        offer
            .with(Field::options("seat", "交易对手", peers))
            .with(Field::number(
                "cash",
                "现金差额（正付负收）",
                -2_147_483_647,
                self.people[p].cash,
                0,
            ))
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
        if self
            .people
            .iter()
            .enumerate()
            .any(|(q, person)| !person.out && !self.assets(q).is_empty())
        {
            let mut trade = self.trade_offer(p, None);
            // 离线席位和兜底共用一份可编辑的收购示例，建房优先于收购。
            if let Some((seat, cell, cash)) = self.turn_purchase(p) {
                trade.example = Some(json!({"seat":seat,"take":asset_name(cell),"cash":cash}));
                let before_end = out.iter().position(|o| o.id == "end").unwrap_or(out.len());
                out.insert(before_end, trade);
            } else {
                out.push(trade);
            }
        }
        if self.allow_off_turn_banking && matches!(self.stage, Stage::End | Stage::Roll) {
            out.push(
                Offer::new("desk", "邀请他人办理银行业务").with(Field::options(
                    "seat",
                    "邀请对象",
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
