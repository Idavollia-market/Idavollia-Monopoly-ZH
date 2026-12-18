//! 骰子、落点与银行结算。多席收付逐笔入队，遇到需要玩家决定的事项即暂停。

use crate::{catalog::*, state::*};
use plugin_sdk::{PluginRng, abi::NewEvent};
use serde_json::json;

impl Board {
    pub fn roll(&mut self, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        let p = self.turn;
        self.route = vec![self.people[p].pos];
        self.dice = roll_dice(rng);
        let [a, b] = self.dice;
        let pair = a == b;
        self.announce(
            events,
            "dice_rolled",
            Some(p),
            format!("{} 掷出 {a} 和 {b}。", self.name(p)),
        );
        if let Some(attempt) = self.people[p].jail {
            if !pair && attempt < 2 {
                self.people[p].jail = Some(attempt + 1);
                self.stage = Stage::End;
                return;
            }
            self.people[p].jail = None;
            if !pair {
                self.todo.push_back(Task::Pay(p, None, 50));
            }
        } else {
            self.doubles = if pair { self.doubles + 1 } else { 0 };
            if self.doubles == 3 {
                self.jail(events);
                self.stage = Stage::End;
                return;
            }
        }
        let cell = (self.people[p].pos + usize::from(a + b)) % CELLS;
        self.todo.push_back(Task::Move {
            cell,
            salary: true,
            double_rent: false,
        });
        self.todo.push_back(Task::AfterRoll {
            extra: self.doubles > 0,
        });
        self.stage = Stage::Busy;
    }
    fn move_pawn(&mut self, cell: usize, salary: bool, events: &mut Vec<NewEvent>) {
        let p = self.turn;
        let from = self.people[p].pos;
        self.people[p].pos = cell;
        self.route.push(cell);
        let crossing = salary && cell <= from;
        let withheld = crossing && std::mem::take(&mut self.people[p].skip_salary);
        if crossing && !withheld {
            self.people[p].cash += 200;
        }
        let salary_note = if withheld {
            "，按公益金牌免发本次工资"
        } else if crossing {
            "，领取起点工资 200"
        } else {
            ""
        };
        let message = format!(
            "{} 从{}到达{}{salary_note}。",
            self.name(p),
            NAMES[from],
            NAMES[cell]
        );
        self.announce(events, "pawn_moved", Some(p), message);
        // 记录实际经过的格子。直接入狱不经过沿途地块。
        let mut path = vec![];
        if salary || cell != 10 {
            let mut cursor = from;
            while cursor != cell {
                cursor = (cursor + if salary { 1 } else { CELLS - 1 }) % CELLS;
                if cursor != cell {
                    path.push(cursor);
                }
            }
        }
        let e = events.last_mut().unwrap();
        e.payload["from"] = json!(from);
        e.payload["to"] = json!(cell);
        e.payload["via"] = json!(path);
        e.payload["token"] = json!(self.people[p].token);
    }
    fn jail(&mut self, events: &mut Vec<NewEvent>) {
        self.move_pawn(10, false, events);
        self.doubles = 0;
        self.people[self.turn].jail = Some(0);
        self.announce(
            events,
            "sent_to_jail",
            Some(self.turn),
            format!("{} 入狱，本回合结束。", self.name(self.turn)),
        );
    }
    fn draw(&mut self, chance: bool, events: &mut Vec<NewEvent>) {
        let p = self.turn;
        let pile = usize::from(chance);
        let face = self.decks[pile]
            .pop_front()
            .expect("两副牌中均有不留手的牌");
        self.last_card = Some(face);
        let (title, effect) = event_card(face);
        self.announce(
            events,
            "card_drawn",
            Some(p),
            format!(
                "{} 抽到{}：{title}。",
                self.name(p),
                if chance { "机会" } else { "公益金" }
            ),
        );
        events.last_mut().unwrap().payload["art"] = json!(face_asset(face));
        use Effect::*;
        if matches!(effect, Pass) {
            self.people[p].passes.push(face);
            return;
        }
        self.decks[pile].push_back(face);
        let pos = self.people[p].pos;
        let forward = |cell| Task::Move {
            cell,
            salary: true,
            double_rent: false,
        };
        match effect {
            Cash(n) if n >= 0 => self.people[p].cash += n,
            Cash(n) => self.schedule([Task::Pay(p, None, -n)]),
            Each(n) => {
                let tasks = (1..self.people.len())
                    .map(|i| (p + i) % self.people.len())
                    .filter(|&i| !self.people[i].out)
                    .map(|i| {
                        if n > 0 {
                            Task::Pay(i, Some(p), n)
                        } else {
                            Task::Pay(p, Some(i), -n)
                        }
                    })
                    .collect::<Vec<_>>();
                self.schedule(tasks);
            }
            Advance(c) => self.schedule([forward(c)]),
            Rail => {
                let cell = [5, 15, 25, 35].into_iter().find(|&c| c > pos).unwrap_or(5);
                self.schedule([Task::Move {
                    cell,
                    salary: true,
                    double_rent: true,
                }]);
            }
            Utility => self.schedule([forward(if pos < 12 || pos >= 28 { 12 } else { 28 })]),
            BackTo(c) => self.schedule([Task::Move {
                cell: c,
                salary: false,
                double_rent: false,
            }]),
            BackThree => self.schedule([Task::Move {
                cell: (pos + CELLS - 3) % CELLS,
                salary: false,
                double_rent: false,
            }]),
            Jail { skip_salary } => {
                self.people[p].skip_salary |= skip_salary;
                self.jail(events);
            }
            Repairs { house, hotel, all } => {
                let total = self
                    .lots
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| all || l.owner == Some(p))
                    .map(|(c, _)| {
                        let (h, t) = self.buildings(c);
                        h as Money * house + t as Money * hotel
                    })
                    .sum();
                self.schedule([Task::Pay(p, None, total)]);
            }
            Pass => unreachable!(),
        }
    }
    fn land(&mut self, double_rent: bool, events: &mut Vec<NewEvent>) {
        let p = self.turn;
        let cell = self.people[p].pos;
        if deed(cell).is_some() {
            if let Some(owner) = self.lots[cell].owner {
                if owner != p {
                    let amount = self.rent(cell, double_rent);
                    self.schedule([Task::Pay(p, Some(owner), amount)]);
                }
            } else {
                self.stage = Stage::Buy(cell);
            }
            return;
        }
        match cell {
            2 | 17 | 33 => self.draw(false, events),
            7 | 22 | 36 => self.draw(true, events),
            4 => self.stage = Stage::Tax,
            30 => self.jail(events),
            38 => self.schedule([Task::Pay(p, None, 100)]),
            _ => {}
        }
    }
    fn pay(&mut self, from: Seat, to: Option<Seat>, amount: Money, events: &mut Vec<NewEvent>) {
        if amount == 0 || self.people[from].out || to.is_some_and(|p| self.people[p].out) {
            return;
        }
        if self.people[from].cash < amount {
            self.stage = Stage::Debt { from, to, amount };
            self.announce(
                events,
                "payment_due",
                Some(from),
                format!("{} 需筹款支付 {amount}。", self.name(from)),
            );
            return;
        }
        self.people[from].cash -= amount;
        if let Some(p) = to {
            self.people[p].cash += amount;
        }
        self.announce(
            events,
            "payment",
            Some(from),
            format!(
                "{} 向{}支付 {amount}。",
                self.name(from),
                to.map(|p| self.name(p)).unwrap_or("银行")
            ),
        );
        if let Some(p) = to {
            // 已结清的公开付款只附收款人，不传任一方的余额。
            events.last_mut().unwrap().payload["recipient"] = json!(self.people[p].seat.actor_id);
        }
    }
    /// 破产先结清建筑，再向债权人转移现金和地契。欠银行时清抵押并逐张启动拍卖。
    pub fn bankrupt(&mut self, p: Seat, creditor: Option<Seat>, events: &mut Vec<NewEvent>) {
        let mut tasks = Vec::new();
        for (cell, l) in self
            .lots
            .iter_mut()
            .enumerate()
            .filter(|(_, l)| l.owner == Some(p))
        {
            self.people[p].cash += l.costs.drain(..).map(|v| v / 2).sum::<Money>();
            l.owner = creditor;
            if let Some(q) = creditor {
                if l.mortgaged {
                    tasks.push(Task::ReceiveMortgage(q, cell));
                }
            } else {
                l.mortgaged = false;
                tasks.push(Task::Auction(Item::Land(cell)));
            }
        }
        let cash = std::mem::take(&mut self.people[p].cash);
        let passes = std::mem::take(&mut self.people[p].passes);
        if let Some(q) = creditor {
            self.people[q].cash += cash;
            self.people[q].passes.extend(passes);
        } else {
            for face in passes {
                self.decks[usize::from(face >= 120)].push_back(face);
            }
        }
        self.people[p].out = true;
        self.people[p].jail = None;
        self.stage = Stage::Busy;
        self.announce(
            events,
            "bankruptcy",
            Some(p),
            format!(
                "{} 破产，资产交给{}。",
                self.name(p),
                creditor.map(|q| self.name(q)).unwrap_or("银行")
            ),
        );
        let live = self.people.iter().filter(|v| !v.out).count();
        if live == 1 {
            self.finish("只余一位未破产玩家", events);
            return;
        }
        if self.mode == Mode::Short && self.people.len() - live >= 2 {
            tasks.retain(|task| matches!(task, Task::ReceiveMortgage(..)));
            tasks.push(Task::FinishShort);
        }
        self.schedule(tasks);
    }
    pub fn resolve(&mut self, events: &mut Vec<NewEvent>) {
        while matches!(self.stage, Stage::Busy) {
            let task = self.todo.pop_front().expect("非终局结算后必须有回合或响应");
            match task {
                Task::Resume(Stage::Debt { from, to, amount }) => {
                    self.pay(from, to, amount, events)
                }
                // 接手抵押地产可能使受让方在银行窗口破产，恢复前重新核对席位。
                Task::Resume(Stage::Desk(p)) if self.people[p].out => {}
                Task::Resume(Stage::Roll | Stage::End | Stage::Buy(_))
                    if self.people[self.turn].out =>
                {
                    if self.todo.is_empty() {
                        self.next_turn(events);
                    }
                }
                Task::Resume(stage) => self.stage = stage,
                Task::Pay(from, to, n) => self.pay(from, to, n, events),
                Task::Move {
                    cell,
                    salary,
                    double_rent,
                } if !self.people[self.turn].out => {
                    self.move_pawn(cell, salary, events);
                    self.schedule([Task::Land { double_rent }]);
                }
                Task::Land { double_rent } if !self.people[self.turn].out => {
                    self.land(double_rent, events)
                }
                Task::AfterRoll { extra } => {
                    if self.people[self.turn].out {
                        self.next_turn(events);
                    } else if extra && self.people[self.turn].jail.is_none() {
                        self.stage = Stage::Roll;
                    } else {
                        self.stage = Stage::End;
                    }
                }
                Task::NextTurn => self.next_turn(events),
                Task::FinishShort => self.finish("短局出现第二位破产玩家", events),
                Task::Auction(item) => self.start_auction(item),
                Task::ReceiveMortgage(seat, cell)
                    if self.lots[cell].owner == Some(seat) && self.lots[cell].mortgaged =>
                {
                    self.stage = Stage::Transfer { seat, cell };
                }
                _ => {}
            }
        }
    }
}
