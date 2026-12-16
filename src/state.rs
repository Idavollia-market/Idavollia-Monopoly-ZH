//! 权威棋局与顺序决策。待执行队列保留付债、破产拍卖、双骰连掷之间的恢复位置。

use crate::catalog::*;
use plugin_sdk::{PluginRng, abi::*};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::VecDeque;

/// 内部席位下标，独立于房间显示的座号。
pub(crate) type Seat = usize;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Mode {
    Classic,
    Short,
    Timed(u32),
}
impl Mode {
    pub fn label(self) -> String {
        match self {
            Self::Classic => "经典局".into(),
            Self::Short => "短局".into(),
            Self::Timed(n) => format!("约定 {n} 轮"),
        }
    }
    pub fn houses(self) -> usize {
        if self == Self::Short { 3 } else { 4 }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Player {
    pub seat: PlayerSeatView,
    pub cash: Money,
    pub pos: usize,
    pub jail: Option<u8>,
    pub out: bool,
    pub passes: Vec<u8>,
    pub token: Option<usize>,
    pub skip_salary: bool,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Lot {
    pub owner: Option<Seat>,
    pub mortgaged: bool,
    /// 按建造顺序保存成交价，银行回购时可还原竞拍建筑的实际成本。
    pub costs: Vec<Money>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) enum Item {
    Land(usize),
    Building { hotel: bool },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Auction {
    pub item: Item,
    pub bidders: Vec<Seat>,
    pub actor: Seat,
    pub high: Money,
    pub leader: Option<Seat>,
    pub site: Option<usize>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Deal {
    pub from: Seat,
    pub to: Seat,
    pub give: Vec<usize>,
    pub take: Vec<usize>,
    pub cash: Money,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
/// 一次只向一个席位开放的局面决策。
pub(crate) enum Stage {
    Setup,
    Pawn(Seat),
    Roll,
    End,
    Buy(usize),
    Tax,
    Auction(Auction),
    Debt {
        from: Seat,
        to: Option<Seat>,
        amount: Money,
    },
    Transfer {
        seat: Seat,
        cell: usize,
    },
    Desk(Seat),
    Draft(Deal),
    Reply(Deal),
    Busy,
    Over,
}
impl Stage {
    /// 协议使用稳定标识；中文名称随投影传给没有安装本包的席位。
    pub fn labels(&self) -> (&'static str, &'static str) {
        match self {
            Self::Setup => ("setup", "选择玩法"),
            Self::Pawn(_) => ("pawn", "选择棋子"),
            Self::Roll => ("roll", "掷骰"),
            Self::End => ("end_turn", "回合经营"),
            Self::Buy(_) => ("purchase", "购地"),
            Self::Tax => ("income_tax", "所得税"),
            Self::Auction(_) => ("auction", "公开竞拍"),
            Self::Debt { .. } => ("debt", "筹款清偿"),
            Self::Transfer { .. } => ("transfer", "接手抵押"),
            Self::Desk(_) => ("desk", "银行业务"),
            Self::Draft(_) => ("draft", "起草交易"),
            Self::Reply(_) => ("reply", "确认交易"),
            Self::Busy => ("settle", "银行结算"),
            Self::Over => ("over", "终局结算"),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
/// 交互响应之后仍需执行的银行或回合结算步骤。
pub(crate) enum Task {
    Resume(Stage),
    Pay(Seat, Option<Seat>, Money),
    Move {
        cell: usize,
        salary: bool,
        double_rent: bool,
    },
    Land {
        double_rent: bool,
    },
    AfterRoll {
        extra: bool,
    },
    Auction(Item),
    NextTurn,
    ReceiveMortgage(Seat, usize),
    FinishShort,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
/// 仅由规则执行与事件溯源读取的完整棋局。
pub(crate) struct Board {
    pub room: String,
    pub people: Vec<Player>,
    pub lots: Vec<Lot>,
    pub decks: [VecDeque<u8>; 2],
    pub mode: Mode,
    pub turn: Seat,
    pub start: Seat,
    pub round: u32,
    pub doubles: u8,
    pub dice: [u8; 2],
    pub stage: Stage,
    pub todo: VecDeque<Task>,
    pub last_card: Option<u8>,
    pub summary: String,
    pub outcome: Option<VictoryResult>,
    pub route: Vec<usize>,
    pub suggested_this_turn: bool,
}

pub(crate) fn roll_dice(rng: &mut impl PluginRng) -> [u8; 2] {
    [
        rng.gen_range_usize(1..7) as u8,
        rng.gen_range_usize(1..7) as u8,
    ]
}
impl Board {
    /// 洗好两副牌并按同点重掷规则确定先手。
    pub fn new(room: String, seats: Vec<PlayerSeatView>, rng: &mut impl PluginRng) -> Self {
        let people: Vec<_> = seats
            .into_iter()
            .map(|seat| Player {
                seat,
                cash: 1500,
                pos: 0,
                jail: None,
                out: false,
                passes: vec![],
                token: None,
                skip_salary: false,
            })
            .collect();
        let mut candidates: Vec<Seat> = (0..people.len()).collect();
        while candidates.len() > 1 {
            let rolls: Vec<_> = candidates
                .iter()
                .map(|_| roll_dice(rng).iter().sum::<u8>())
                .collect();
            let best = *rolls.iter().max().unwrap();
            candidates = candidates
                .into_iter()
                .zip(rolls)
                .filter_map(|(p, d)| (d == best).then_some(p))
                .collect();
        }
        let start = candidates[0];
        let decks = [false, true].map(|chance| {
            let mut cards = deck(chance);
            rng.shuffle(&mut cards);
            cards.into()
        });
        let summary = format!(
            "{} 掷出最高点，选择玩法。每席起始资金 1500。",
            people[start].seat.display_name
        );
        Self {
            room,
            people,
            lots: vec![Lot::default(); CELLS],
            decks,
            mode: Mode::Classic,
            turn: start,
            start,
            round: 1,
            doubles: 0,
            dice: [0, 0],
            stage: Stage::Setup,
            todo: VecDeque::new(),
            last_card: None,
            summary,
            outcome: None,
            route: vec![0],
            suggested_this_turn: false,
        }
    }
    pub fn actor(&self) -> Option<Seat> {
        Some(match &self.stage {
            Stage::Pawn(p)
            | Stage::Desk(p)
            | Stage::Transfer { seat: p, .. }
            | Stage::Debt { from: p, .. } => *p,
            Stage::Auction(a) => a.actor,
            Stage::Draft(d) => d.from,
            Stage::Reply(d) => d.to,
            Stage::Over | Stage::Busy => return None,
            _ => self.turn,
        })
    }
    pub fn phase(&self) -> Phase {
        Phase {
            name: self.stage.labels().0.into(),
            round_num: self.round,
            floor_mode: FloorMode::Sequential,
            active_speaker_id: self.actor().map(|p| self.people[p].seat.actor_id.clone()),
        }
    }
    pub fn name(&self, p: Seat) -> &str {
        &self.people[p].seat.display_name
    }
    pub fn announce(
        &mut self,
        events: &mut Vec<NewEvent>,
        kind: &str,
        p: Option<Seat>,
        message: String,
    ) {
        self.summary = message.clone();
        events.push(NewEvent {
            event_type: kind.into(),
            actor_id: p.map(|n| self.people[n].seat.actor_id.clone()),
            payload: json!({"summary":message}),
            visibility: VisibilityScope::Public,
        });
    }
    pub fn schedule(&mut self, tasks: impl IntoIterator<Item = Task>) {
        let mut front: VecDeque<_> = tasks.into_iter().collect();
        front.append(&mut self.todo);
        self.todo = front;
    }
    pub fn start_game(&mut self, mode: Mode, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        self.mode = mode;
        if mode != Mode::Classic {
            let mut titles: Vec<_> = (0..CELLS).filter(|&c| deed(c).is_some()).collect();
            rng.shuffle(&mut titles);
            for (n, cards) in titles.chunks_exact(2).take(self.people.len()).enumerate() {
                let p = (self.start + n) % self.people.len();
                for &c in cards {
                    self.lots[c].owner = Some(p);
                    self.people[p].cash -= deed(c).unwrap().price;
                }
            }
        }
        self.stage = Stage::Pawn(self.start);
        self.announce(
            events,
            "game_started",
            Some(self.turn),
            format!(
                "{}开始，由 {} 先选棋子。",
                mode.label(),
                self.name(self.turn)
            ),
        );
    }
    pub fn buildings(&self, cell: usize) -> (usize, usize) {
        let n = self.lots[cell].costs.len();
        if n > self.mode.houses() {
            (0, 1)
        } else {
            (n, 0)
        }
    }
    pub fn stock(&self) -> (usize, usize) {
        let (mut houses, mut hotels) = (32, 12);
        for c in 0..CELLS {
            let (h, t) = self.buildings(c);
            houses -= h;
            hotels -= t;
        }
        (houses, hotels)
    }
    pub fn group(&self, c: usize) -> &'static [usize] {
        deed(c)
            .and_then(Deed::group)
            .map(group_cells)
            .unwrap_or(&[])
    }
    pub fn can_build(&self, p: Seat, c: usize) -> bool {
        let group = self.group(c);
        let n = self.lots[c].costs.len();
        !group.is_empty()
            && n <= self.mode.houses()
            && group.iter().all(|&g| {
                let l = &self.lots[g];
                l.owner == Some(p) && !l.mortgaged && l.costs.len() >= n
            })
    }
    pub fn can_sell_one(&self, p: Seat, c: usize) -> bool {
        let l = &self.lots[c];
        l.owner == Some(p)
            && !l.costs.is_empty()
            && self
                .group(c)
                .iter()
                .all(|&g| self.lots[g].costs.len() <= l.costs.len())
            && (self.buildings(c).1 == 0 || self.stock().0 >= self.mode.houses())
    }
    pub fn unbuilt_group(&self, c: usize) -> bool {
        self.group(c).iter().all(|&g| self.lots[g].costs.is_empty())
    }
    pub fn assets(&self, p: Seat) -> Vec<usize> {
        let mut a: Vec<_> = (0..CELLS)
            .filter(|&c| self.lots[c].owner == Some(p) && self.unbuilt_group(c))
            .collect();
        a.extend(self.people[p].passes.iter().map(|&f| f as usize));
        a
    }
    /// 按落点查租金；抵押不影响其他同组未抵押地的成套地租。
    pub fn rent(&self, c: usize, double_rail: bool) -> Money {
        let lot = &self.lots[c];
        let Some(owner) = lot.owner else { return 0 };
        if lot.mortgaged {
            return 0;
        }
        match deed(c).unwrap().kind {
            Kind::Street { group, rents, .. } => {
                let level = lot.costs.len();
                if level == 0
                    && group_cells(group)
                        .iter()
                        .all(|&i| self.lots[i].owner == Some(owner))
                {
                    2 * rents[0]
                } else {
                    rents[if level > self.mode.houses() { 5 } else { level }]
                }
            }
            Kind::Rail => {
                rail_rent(
                    c,
                    [5, 15, 25, 35]
                        .iter()
                        .filter(|&&i| self.lots[i].owner == Some(owner))
                        .count(),
                ) * if double_rail { 2 } else { 1 }
            }
            Kind::Utility => {
                self.dice.iter().map(|&d| Money::from(d)).sum::<Money>()
                    * if [12, 28].iter().all(|&i| self.lots[i].owner == Some(owner)) {
                        10
                    } else {
                        4
                    }
            }
        }
    }
    pub fn cash_if_liquidated(&self, p: Seat) -> Money {
        self.people[p].cash
            + self
                .lots
                .iter()
                .enumerate()
                .filter(|(_, l)| l.owner == Some(p))
                .map(|(c, l)| {
                    l.costs.iter().map(|n| n / 2).sum::<Money>()
                        + if l.mortgaged {
                            0
                        } else {
                            deed(c).unwrap().mortgage()
                        }
                })
                .sum::<Money>()
    }
    pub fn worth(&self, p: Seat, for_tax: bool) -> Money {
        self.people[p].cash
            + self
                .lots
                .iter()
                .enumerate()
                .filter(|(_, l)| l.owner == Some(p))
                .map(|(c, l)| {
                    let price = deed(c).unwrap().price;
                    l.costs.iter().sum::<Money>()
                        + if l.mortgaged && !for_tax {
                            price / 2
                        } else {
                            price
                        }
                })
                .sum::<Money>()
    }
    pub fn finish(&mut self, reason: &str, events: &mut Vec<NewEvent>) {
        let live: Vec<_> = (0..self.people.len())
            .filter(|&p| !self.people[p].out)
            .collect();
        let best = live
            .iter()
            .map(|&p| self.worth(p, false))
            .max()
            .unwrap_or(0);
        let winners: Vec<_> = live
            .into_iter()
            .filter(|&p| self.worth(p, false) == best)
            .collect();
        let names = winners
            .iter()
            .map(|&p| self.name(p))
            .collect::<Vec<_>>()
            .join("、");
        let summary = format!("{reason}。{names} 胜出，资产总值 {best}。");
        self.outcome = Some(VictoryResult {
            winning_teams: vec![],
            winner_ids: winners
                .iter()
                .map(|&p| self.people[p].seat.actor_id.clone())
                .collect(),
            reason: reason.into(),
            summary: summary.clone(),
        });
        self.stage = Stage::Over;
        self.todo.clear();
        self.announce(events, "game_over", None, summary);
    }
    pub fn next_turn(&mut self, events: &mut Vec<NewEvent>) {
        self.doubles = 0;
        self.suggested_this_turn = false;
        loop {
            self.turn = (self.turn + 1) % self.people.len();
            if self.turn == self.start {
                if matches!(self.mode,Mode::Timed(n) if self.round>=n) {
                    self.finish("已完成约定轮数", events);
                    return;
                }
                self.round += 1;
            }
            if !self.people[self.turn].out {
                break;
            }
        }
        self.stage = Stage::Roll;
    }
}
