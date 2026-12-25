//! 裁剪投影与桌面演出。银行现金和交易草案按席位分发，未来牌序始终留在规则状态中。

use crate::{catalog::*, economy::asset_name, offers::Offer, state::*};
use plugin_sdk::{CueBuilder, PresentationBuilder, abi::*};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[cfg(test)]
fn cell_art(c: usize) -> String {
    format!("{}_{}", if deed(c).is_some() { "deed" } else { "space" }, c)
}
// 出狱卡按公开牌面计数，物资浮层和 AI 视角读取同一份持牌说明。
fn held_passes(p: &Player) -> impl Iterator<Item = (u8, String)> {
    let mut counts = BTreeMap::new();
    for &face in &p.passes {
        *counts.entry(face).or_insert(0usize) += 1;
    }
    counts
        .into_iter()
        .map(|(face, count)| (face, format!("{} × {count}", asset_name(usize::from(face)))))
}
#[cfg(test)]
fn printed_rent(c: usize) -> String {
    match deed(c).map(|d| d.kind) {
        Some(Kind::Street { rents: r, .. }) => format!(
            "地租 {} · 一至四房 {}/{}/{}/{} · 旅馆 {}",
            r[0], r[1], r[2], r[3], r[4], r[5]
        ),
        Some(Kind::Rail) => format!(
            "持有一至四条铁路的租金：25 / 50 / 100 / {}",
            rail_rent(c, 4)
        ),
        Some(Kind::Utility) => "持有一项按骰点 ×4，两项按骰点 ×10".into(),
        None => match c {
            0 => "每经过或抵达一次领取 200",
            2 | 17 | 33 => "翻开一张公益金，依牌面结算",
            7 | 22 | 36 => "翻开一张机会，依牌面结算",
            4 => "选择缴 200 或总资产的 10%",
            10 => "正常到达仅为探访",
            20 => "在此休息",
            30 => "直接移至监狱，本回合结束",
            38 => "向银行缴纳 100",
            _ => "",
        }
        .into(),
    }
}
#[cfg(test)]
fn deed_text(c: usize) -> String {
    if let Some(d) = deed(c) {
        let mut s = format!(
            "购价 {} · 抵押 {}。{}",
            d.price,
            d.mortgage(),
            printed_rent(c)
        );
        if d.building() > 0 {
            s.push_str(&format!("。建造每级 {}", d.building()));
        }
        s
    } else {
        printed_rent(c)
    }
}
impl Board {
    fn mine(&self, v: &ViewerContext) -> Option<Seat> {
        (v.access == ViewerAccess::Player)
            .then(|| {
                self.people
                    .iter()
                    .position(|p| p.seat.actor_id == v.viewer_id)
            })
            .flatten()
    }
    fn prompt(&self) -> String {
        let name = self.actor().map(|p| self.name(p)).unwrap_or("");
        match &self.stage {
            Stage::Roll => format!("{name} 掷骰或办理银行业务"),
            Stage::End => format!("{name} 可经营资产或结束回合"),
            Stage::Buy(c) => format!(
                "{} · 售价 {}，可购买或拍卖",
                NAMES[*c],
                deed(*c).unwrap().price
            ),
            Stage::Tax => "选择所得税计征方式".into(),
            Stage::Auction(a) => {
                let what = match a.item {
                    Item::Land(c) => NAMES[c],
                    Item::Building { hotel: true } => "最后一间旅馆",
                    Item::Building { hotel: false } => "最后一栋房屋",
                };
                format!(
                    "拍卖{what} · {} · 轮到{name}",
                    a.leader
                        .map(|p| format!("{} 出价 {}", self.name(p), a.high))
                        .unwrap_or_else(|| "尚无人出价".into())
                )
            }
            Stage::Debt { from, to, amount } => format!(
                "{} 须向{}筹付 {amount}",
                self.name(*from),
                to.map(|p| self.name(p)).unwrap_or("银行")
            ),
            Stage::Transfer { cell, .. } => format!("{name} 处理{}的抵押", NAMES[*cell]),
            Stage::Desk(_) => format!("{name} 办理银行业务"),
            Stage::Reply(_) => format!("{name} 决定是否接受报价"),
            Stage::Over => "对局结束".into(),
            Stage::Busy => "银行结算中".into(),
        }
    }
    fn public(&self) -> Value {
        let seats = self
            .people
            .iter()
            .enumerate()
            .map(|(i,p)| {
                let mut data = json!({
                    "tradable":self.assets(i),
                    "pos": p.pos, "jail": p.jail, "out": p.out, "token": p.token,
                    "passes": p.passes.len(), "skip_salary": p.skip_salary,
                    "held_passes": held_passes(p).map(|(face, label)| json!({"face":face,"name":asset_name(face.into()),"label":label,"detail":event_card(face).0})).collect::<Vec<_>>()
                });
                data.as_object_mut().unwrap().retain(|key, value| {
                    !value.is_null()
                        && !(matches!(key.as_str(), "held_passes" | "passes") && p.passes.is_empty())
                        && !(matches!(key.as_str(), "out" | "skip_salary") && value == false)
                });
                data
            })
            .collect::<Vec<_>>();
        let lots = self
            .lots
            .iter()
            .enumerate()
            .filter_map(|(c, l)| {
                l.owner.map(|p| {
                    json!([
                        c,
                        p,
                        if self.buildings(c).1 > 0 {
                            -1
                        } else {
                            l.costs.len() as i32
                        },
                        l.mortgaged
                    ])
                })
            })
            .collect::<Vec<_>>();
        let standings = self.outcome.as_ref().map(|_| {
            (0..self.people.len())
                .map(|p| self.worth(p, false))
                .collect::<Vec<_>>()
        });
        let prompt = self.prompt();
        let mut data = json!({"summary":self.summary,"prompt":prompt,"phase_label":self.stage.labels().1,"mode":self.mode.label(),"turn":self.turn,"dice":self.dice,
            "allow_off_turn_banking":self.allow_off_turn_banking,
            "alive_ids":self.people.iter().filter(|p|!p.out).map(|p|&p.seat.actor_id).collect::<Vec<_>>(),
            "route": self.route, "stock":self.stock(),"deck_counts":[self.decks[0].len(),self.decks[1].len()],"seats":seats,"lots":lots,
            "last_event_id":self.last_card,"last_text":self.last_card.map(|f|event_card(f).0),"standings":standings});
        if let Stage::Auction(a) = &self.stage {
            data["auction"] = json!({"price":a.high,"leader":a.leader,"remaining":a.bidders.len()});
        }
        data.as_object_mut()
            .unwrap()
            .retain(|key, value| !value.is_null() && !(key == "lots" && lots.is_empty()));
        data
    }
    fn private(&self, v: &ViewerContext) -> Value {
        let seat = self.mine(v);
        let privileged = matches!(
            v.access,
            ViewerAccess::GameMaster
                | ViewerAccess::AuthorizedSpectator
                | ViewerAccess::AuthorizedReplay
        );
        if !privileged && seat.is_none() {
            return json!({});
        }
        let mut data = json!({});
        if let Some(p) = seat {
            data["cash"] = json!(self.people[p].cash);
            if let Some((seller, cell, price)) = self.turn_purchase(p) {
                data["suggestion"] = json!({"seat":seller,"cell":cell,"cash":price});
            }
        }
        if privileged {
            data["balances"] = json!(self.people.iter().map(|p| p.cash).collect::<Vec<_>>());
        }
        let deal = match &self.stage {
            Stage::Reply(d) if privileged || seat == Some(d.from) || seat == Some(d.to) => Some(d),
            _ => None,
        };
        if let Some(d) = deal {
            data["deal"] = json!(d);
            data["deal"]["remaining"] = json!(MAX_COUNTERS - d.counters);
        }
        data
    }
    fn offers_for(&self, v: &ViewerContext) -> Vec<Offer> {
        let mine = self.mine(v);
        if mine.is_some() && mine == self.actor() {
            self.offers()
        } else {
            vec![]
        }
    }
    /// 棋盘内的个人物资读取本席预览，侧栏仅展示公开产权和竞拍。
    pub fn view(&self, v: ViewerContext) -> ProjectedView {
        let phase = self.phase();
        let offers = self.offers_for(&v);
        let mut private = self.private(&v);
        if let Some(p) = self.mine(&v) {
            if let Stage::Buy(c) = self.stage {
                if self.actor() == Some(p) {
                    private["purchase_balance"] =
                        json!(self.people[p].cash - deed(c).unwrap().price);
                }
            }
            if let Stage::Debt { from, amount, .. } = self.stage {
                if from == p {
                    private["shortfall"] = json!((amount - self.people[p].cash).max(0));
                }
            }
            for offer in &offers {
                if !matches!(offer.id, "build" | "mortgage") {
                    continue;
                }
                let mut preview = Vec::new();
                for &(id, _) in &offer.fields[0].options {
                    let c = id as usize;
                    let deed = deed(c).unwrap();
                    if offer.id == "build" {
                        let mut trial = self.clone();
                        trial.lots[c].costs.push(deed.building());
                        preview.push(json!([
                            c,
                            deed.building(),
                            self.rent(c, false),
                            trial.rent(c, false),
                            trial.buildings(c).1 > 0
                        ]));
                    } else {
                        preview.push(json!([c, deed.mortgage()]));
                    }
                }
                private[offer.id] = Value::Array(preview);
            }
        }
        let panel = |id: &str| {
            item(StageComponent::NamedSandboxPanel {
                panel_id: id.into(),
            })
            .key(id)
        };
        let mut details = Vec::new();
        if matches!(self.stage, Stage::Auction(_)) {
            details.push(panel("auction"));
        }
        details.push(panel("ownership"));
        let mut panels = vec![panel("board").width(fr(3)).min_width(880).height(auto())];
        panels.push(
            row(details
                .into_iter()
                .map(|node| node.width(fr(1)).min_width(280)))
            .collapse(Collapse::Wrap)
            .gap(GapToken::Md)
            .key("property")
            .width(fr(1))
            .min_width(280)
            .max_width(380),
        );
        let mut ui = vec![layout(row(panels))];
        let mut entries = vec![];
        if let Some(n) = private["cash"].as_i64() {
            entries.push(SecretEntry {
                label: "现金".into(),
                content: format!("{n} 元"),
                asset_id: None,
            });
        }
        if let Some(arr) = private["balances"].as_array() {
            for (p, n) in arr.iter().enumerate() {
                entries.push(SecretEntry {
                    label: self.name(p).into(),
                    content: format!("现金 {n}"),
                    asset_id: None,
                });
            }
        }
        if private.get("deal").is_some() {
            if let Stage::Reply(d) = &self.stage {
                let names = |a: &Vec<usize>| {
                    if a.is_empty() {
                        "无".into()
                    } else {
                        a.iter()
                            .map(|&n| asset_name(n))
                            .collect::<Vec<_>>()
                            .join("、")
                    }
                };
                entries.push(SecretEntry {
                    label: "交易明细".into(),
                    content: format!(
                        "{} 给出{}；向{}索取{}。现金差额 {}（正数为发起方付款）。",
                        self.name(d.from),
                        names(&d.give),
                        self.name(d.to),
                        names(&d.take),
                        d.cash
                    ),
                    asset_id: None,
                });
            }
        }
        if !entries.is_empty() {
            ui.push(UiDirective::SecretDrawer {
                entries,
                press_to_reveal: v.access == ViewerAccess::Player,
            });
        }
        ProjectedView {
            room_id: self.room.clone(),
            viewer_id: v.viewer_id,
            phase: phase.name,
            phase_seq: 0,
            round_num: self.round,
            floor_mode: phase.floor_mode,
            active_speaker_id: phase.active_speaker_id,
            players: self.people.iter().map(|p| p.seat.clone()).collect(),
            public_state: self.public(),
            private_state: private,
            allowed_actions: offers.iter().map(Offer::wire).collect(),
            ui_directives: ui,
        }
    }
}
/// 只读取已裁剪的增量事件，重连或复盘跳转时由宿主直接显示最终位置。
pub(crate) fn presentation(events: &[GameEvent]) -> Option<Presentation> {
    let last = events.last()?.seq;
    let moves = events
        .iter()
        .filter(|e| e.event_type == "pawn_moved")
        .count();
    let mut b = if moves > 1 {
        PresentationBuilder::queue(last.to_string())
    } else {
        PresentationBuilder::new(last.to_string())
    };
    for e in events {
        let s = &e.payload;
        let cue = match e.event_type.as_str() {
            "dice_rolled" => CueBuilder::new(MotionKind::Roll)
                .to(BoardAnchor::seat(e.actor_id.as_deref()?))
                .hold_ms(240)
                .result(s["summary"].as_str()?),
            "payment" if s["recipient"].is_string() => CueBuilder::new(MotionKind::Float)
                .from(BoardAnchor::seat(e.actor_id.as_deref()?))
                .to(BoardAnchor::seat(s["recipient"].as_str()?))
                .hold_ms(180)
                .title(s["summary"].as_str()?),
            "title_bought" | "building_bought" | "auction_sold" => {
                CueBuilder::new(MotionKind::Spawn)
                    .to(BoardAnchor::instance(format!(
                        "cell-{}",
                        s["cell"].as_u64()?
                    )))
                    .hold_ms(240)
                    .title(s["summary"].as_str()?)
            }
            "pawn_moved" => {
                let mut movement = CueBuilder::new(MotionKind::Move)
                    .subject(MotionSubject::instance(
                        format!("pawn-{}", e.actor_id.as_deref()?),
                        s["token"].as_u64().map(|n| format!("pawn_{n}")),
                        Some("棋子".into()),
                    ))
                    .from(BoardAnchor::instance(format!(
                        "cell-{}",
                        s["from"].as_u64()?
                    )))
                    .to(BoardAnchor::instance(format!("cell-{}", s["to"].as_u64()?)))
                    .title(s["summary"].as_str()?);
                let path = s["via"].as_array()?;
                for cell in path.iter().filter_map(Value::as_u64) {
                    movement = movement.via(BoardAnchor::instance(format!("cell-{cell}")));
                }
                // 长距离事件移动适当加速，避免阻塞下一步。
                let duration = ((path.len() as u32 + 1) * 150).min(1800);
                movement.hold_ms(duration.saturating_sub(340))
            }
            "card_drawn" => {
                let art = s["art"].as_str()?;
                let n = art.strip_prefix("event_")?.parse::<u8>().ok()?;
                CueBuilder::new(MotionKind::Draw)
                    .subject(MotionSubject::asset(art, None))
                    .face(CardFace::Up)
                    .from(BoardAnchor::pile(if n >= 120 { "chance" } else { "chest" }))
                    .to(BoardAnchor::instance("revealed"))
                    .card_asset(art)
                    .hold_ms(430)
                    .title(event_card(n).0)
            }
            _ => continue,
        };
        b.next_group().push(cue);
    }
    b.build()
}

#[cfg(test)]
pub(crate) fn print_reference() -> Value {
    json!(
        (0..CELLS)
            .map(|c| {
                let mut row = json!({"name":NAMES[c],"detail":deed_text(c),"asset":cell_art(c)});
                if let Some(d) = deed(c) {
                    row["price"] = json!(d.price);
                    row["mortgage"] = json!(d.mortgage());
                    match d.kind {
                        Kind::Street {
                            group,
                            rents,
                            building,
                        } => {
                            row["group"] = json!(group);
                            row["rents"] = json!(rents);
                            row["building"] = json!(building);
                        }
                        Kind::Rail => {
                            row["rail"] =
                                json!((1..=4).map(|n| rail_rent(c, n)).collect::<Vec<_>>());
                        }
                        Kind::Utility => {}
                    }
                }
                row
            })
            .collect::<Vec<_>>()
    )
}

impl Board {
    /// 只提供本席当前报告，跨席标识、旧游标和未知资源一律返回空页。
    pub(crate) fn report(&self, v: &ViewerContext, query: AgentQuery) -> Option<AgentQueryResult> {
        if v.access != ViewerAccess::Player {
            return None;
        }
        let p = self.mine(v)?;
        let key = "portfolio";
        let id = format!("{key}-{p}");
        let title = "资产与现金周转";
        Some(match query {
            AgentQuery::Describe => AgentQueryResult::Description {
                resources: vec![ResourceDescriptor {
                    key: key.into(),
                    label: title.into(),
                    description: "本席地契、建筑回售金额、抵押状态和可办理的银行业务".into(),
                }],
            },
            AgentQuery::List {
                resource,
                cursor,
                limit,
            } => AgentQueryResult::List {
                items: if resource == key && cursor.is_none() && limit > 0 {
                    vec![ResourceSummary {
                        id,
                        title: title.into(),
                        summary: "本席地契、建筑回售金额、抵押状态和可办理的银行业务".into(),
                    }]
                } else {
                    vec![]
                },
                next: None,
            },
            AgentQuery::Get {
                resource,
                id: requested,
                cursor,
                limit,
            } => AgentQueryResult::Detail {
                items: if resource == key && requested == id && cursor.is_none() && limit > 0 {
                    let content = self.report_text(p);
                    vec![ResourceChunk {
                        id,
                        title: title.into(),
                        content,
                    }]
                } else {
                    vec![]
                },
                next: None,
            },
        })
    }

    fn report_text(&self, p: usize) -> String {
        let mut rows = vec![format!(
            "可用现金 {} 元，终局口径总资产 {} 元。",
            self.people[p].cash,
            self.worth(p, false)
        )];
        for (c, lot) in self
            .lots
            .iter()
            .enumerate()
            .filter(|(_, l)| l.owner == Some(p))
        {
            let sale: Money = lot.costs.iter().map(|n| n / 2).sum();
            let (houses, hotels) = self.buildings(c);
            rows.push(format!(
                "{}：{} 房 {} 旅馆，建筑回售合计 {}，{}，抵押面值 {}",
                NAMES[c],
                houses,
                hotels,
                sale,
                if lot.mortgaged {
                    "已抵押"
                } else {
                    "未抵押"
                },
                deed(c).unwrap().mortgage()
            ));
        }
        if self.actor() == Some(p) {
            for o in self
                .offers()
                .iter()
                .filter(|o| matches!(o.id, "build" | "mortgage" | "sell"))
            {
                if let Some(f) = o.fields.first() {
                    rows.push(format!(
                        "{}：{}",
                        o.label,
                        f.options
                            .iter()
                            .map(|x| x.1.as_str())
                            .collect::<Vec<_>>()
                            .join("、")
                    ));
                }
            }
        }
        rows.join("\n")
    }
}
