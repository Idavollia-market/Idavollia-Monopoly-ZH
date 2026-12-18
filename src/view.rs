//! 裁剪投影与桌面演出。银行现金和交易草案按席位分发，未来牌序始终留在规则状态中。

use crate::{catalog::*, economy::asset_name, offers::Offer, state::*};
use plugin_sdk::{CueBuilder, PresentationBuilder, abi::*};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn cell_art(c: usize) -> String {
    format!("{}_{}", if deed(c).is_some() { "deed" } else { "space" }, c)
}
// 出狱卡按公开牌面计数，真人牌桌和 AI 视角读取同一份持牌说明。
fn held_passes(p: &Player) -> impl Iterator<Item = (u8, String)> {
    let mut counts = BTreeMap::new();
    for &face in &p.passes {
        *counts.entry(face).or_insert(0usize) += 1;
    }
    counts
        .into_iter()
        .map(|(face, count)| (face, format!("{} × {count}", asset_name(usize::from(face)))))
}
fn card(art: String, title: String, detail: Option<String>) -> TableCard {
    TableCard {
        instance_id: None,
        asset_id: art,
        alt: title.clone(),
        caption: Some(title),
        detail,
        detail_placement: None,
        face_down: false,
        pick: None,
    }
}
fn zone(id: &str, label: &str, slot: TableSlot, cards: Vec<TableCard>) -> TableZone {
    TableZone {
        id: id.into(),
        slot,
        label: label.into(),
        cards,
        count: None,
        when_field: None,
        order_field: None,
        drops: None,
        tokens: None,
    }
}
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
            Stage::Setup => format!("{name} 选择玩法"),
            Stage::Pawn(_) => format!("{name} 选择棋子"),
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
            Stage::Draft(_) => format!("{name} 起草交易"),
            Stage::Reply(_) => format!("{name} 决定是否接受报价"),
            Stage::Over => "对局结束".into(),
            Stage::Busy => "银行结算中".into(),
        }
    }
    fn public(&self) -> Value {
        let seats = self
            .people
            .iter()
            .map(|p| {
                let mut data = json!({
                    "pos": p.pos, "jail": p.jail, "out": p.out, "token": p.token,
                    "passes": p.passes.len(), "skip_salary": p.skip_salary,
                    "held_passes": held_passes(p).map(|(_, label)| label).collect::<Vec<_>>()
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
            "alive_ids":self.people.iter().filter(|p|!p.out).map(|p|&p.seat.actor_id).collect::<Vec<_>>(),
            "stock":self.stock(),"deck_counts":[self.decks[0].len(),self.decks[1].len()],"seats":seats,"lots":lots,
            "last_event_id":self.last_card,"last_text":self.last_card.map(|f|event_card(f).0),"standings":standings});
        data.as_object_mut().unwrap().retain(|key, value| {
            !value.is_null() && !(key == "lots" && lots.is_empty())
        });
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
        }
        if privileged {
            data["balances"] = json!(self.people.iter().map(|p| p.cash).collect::<Vec<_>>());
        }
        let deal = match &self.stage {
            Stage::Draft(d) if privileged || seat == Some(d.from) => Some(d),
            Stage::Reply(d) if privileged || seat == Some(d.from) || seat == Some(d.to) => Some(d),
            _ => None,
        };
        if let Some(d) = deal {
            data["deal"] = json!(d);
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
    /// 棋盘通栏显示，物资与当前席位的标准动作并排，私密抽屉只接收获准条目。
    pub fn view(&self, v: ViewerContext) -> ProjectedView {
        let phase = self.phase();
        let offers = self.offers_for(&v);
        let private = self.private(&v);
        let mut desk = vec![UiDirective::NamedSandboxPanel {
            panel_id: "wallet".into(),
        }];
        if !offers.is_empty() {
            desk.push(UiDirective::ActionBar);
        }
        let mut ui = vec![
            UiDirective::NamedSandboxPanel {
                panel_id: "board".into(),
            },
            UiDirective::Row { children: desk },
            self.table(&offers),
        ];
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
            if let Stage::Draft(d) | Stage::Reply(d) = &self.stage {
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
    fn table(&self, offers: &[Offer]) -> UiDirective {
        let seats = self
            .people
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut shown: Vec<_> = self
                    .lots
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.owner == Some(i))
                    .map(|(c, l)| {
                        let (h, t) = self.buildings(c);
                        let state = if l.mortgaged {
                            "已抵押".into()
                        } else if t > 0 {
                            "旅馆".into()
                        } else {
                            format!("{h} 房")
                        };
                        card(
                            cell_art(c),
                            format!("{} · {state}", NAMES[c]),
                            Some(deed_text(c)),
                        )
                    })
                    .collect();
                shown.extend(held_passes(p).map(|(face, label)| {
                    card(face_asset(face), label, Some(event_card(face).0.into()))
                }));
                let mut badges = vec![];
                if !p.passes.is_empty() {
                    badges.push(TableBadge {
                        label: format!("出狱卡 × {}", p.passes.len()),
                        tone: BadgeTone::Accent,
                    });
                }
                if p.skip_salary {
                    badges.push(TableBadge {
                        label: "下次过起点停薪".into(),
                        tone: BadgeTone::Accent,
                    });
                }
                TableSeat {
                    actor_id: p.seat.actor_id.clone(),
                    status: if p.out {
                        "已破产".into()
                    } else if p.jail.is_some() {
                        "服刑中".into()
                    } else {
                        NAMES[p.pos].into()
                    },
                    badges,
                    dimmed: p.out,
                    concealed: 0,
                    back_asset: None,
                    token_asset: p.token.map(|n| format!("pawn_{n}")),
                    shown,
                    tokens: None,
                }
            })
            .collect();
        let mut visited = vec![];
        for &c in &self.route {
            if visited
                .iter()
                .any(|x: &TableCard| x.instance_id == Some(format!("cell-{c}")))
            {
                continue;
            }
            let mut tile = card(cell_art(c), NAMES[c].into(), Some(deed_text(c)));
            tile.instance_id = Some(format!("cell-{c}"));
            visited.push(tile);
        }
        let mut zones = vec![zone("path", "棋子经过的地点", TableSlot::Center, visited)];
        if let Some(f) = self.last_card {
            let mut c = card(
                face_asset(f),
                if f >= 120 {
                    "机会".into()
                } else {
                    "公益金".into()
                },
                Some(event_card(f).0.into()),
            );
            c.instance_id = Some("revealed".into());
            zones.push(zone("event", "最近翻开的牌", TableSlot::Center, vec![c]));
        }
        for (i, (id, label)) in [("chest", "公益金"), ("chance", "机会")]
            .into_iter()
            .enumerate()
        {
            let mut back = card(id.into(), label.into(), None);
            back.face_down = true;
            let mut pile = zone(id, label, TableSlot::Pile, vec![back]);
            pile.count = Some(self.decks[i].len() as u32);
            zones.push(pile);
        }
        let mut picks = vec![];
        for o in offers {
            let [f] = o.fields.as_slice() else { continue };
            if !matches!(f.key, "asset" | "token" | "mode") {
                continue;
            }
            for (n, name) in &f.options {
                let art = match f.key {
                    "mode" => format!("mode_{n}"),
                    "token" => format!("pawn_{n}"),
                    _ if *n < CELLS as i64 => cell_art(*n as usize),
                    _ => face_asset(*n as u8),
                };
                let mut c = card(art, name.clone(), Some(o.label.clone()));
                c.pick = Some(TablePick {
                    action_type: o.id.into(),
                    field: f.key.into(),
                    value: json!(n),
                    requires: vec![],
                    target_ids: vec![],
                    primary: true,
                    await_drop: None,
                    hint: None,
                    confirm: Some(true),
                });
                if f.key == "asset" {
                    c.caption = Some(format!("{} · {name}", o.label));
                }
                picks.push(c);
            }
        }
        if !picks.is_empty() {
            zones.push(zone("choices", "可选操作", TableSlot::Choices, picks));
        }
        zones.push(zone(
            "map",
            "完整棋盘",
            TableSlot::Reference,
            vec![card("board".into(), "大西洋城".into(), None)],
        ));
        UiDirective::TableScene {
            center_note: None,
            seats,
            zones,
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
                .result(s["summary"].as_str()?),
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
                for corner in s["via"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_u64)
                {
                    movement = movement.via(BoardAnchor::instance(format!("cell-{corner}")));
                }
                movement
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
            .map(|c| json!({"name":NAMES[c],"detail":deed_text(c),"asset":cell_art(c)}))
            .collect::<Vec<_>>()
    )
}
