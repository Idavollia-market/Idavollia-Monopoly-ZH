//! 银行、公开竞拍与双边交易。房屋库存由已建建筑反算，竞买人和落点在同一次裁决中确定。

use crate::{catalog::*, state::*};
use plugin_sdk::abi::NewEvent;
use serde_json::Value;

pub(crate) fn asset_name(n: usize) -> String {
    if n < CELLS {
        NAMES[n].into()
    } else {
        format!(
            "{}出狱卡（{}）",
            if n >= 120 { "机会" } else { "公益金" },
            if n == 116 { "小狗" } else { "免费出狱" }
        )
    }
}
impl Board {
    pub fn sites(&self, p: Seat, hotel: bool) -> Vec<usize> {
        (0..CELLS)
            .filter(|&c| {
                self.can_build(p, c) && (self.lots[c].costs.len() == self.mode.houses()) == hotel
            })
            .collect()
    }
    pub fn start_auction(&mut self, item: Item) {
        let bidders: Vec<_> = (0..self.people.len())
            .map(|n| (self.turn + n) % self.people.len())
            .filter(|&p| {
                !self.people[p].out
                    && match item {
                        Item::Land(_) => true,
                        Item::Building { hotel } => !self.sites(p, hotel).is_empty(),
                    }
            })
            .collect();
        if let Some(&actor) = bidders.first() {
            self.stage = Stage::Auction(Auction {
                item,
                bidders,
                actor,
                leader: None,
                site: None,
                high: 0,
            });
        }
    }
    pub fn auction_step(
        &mut self,
        mut a: Auction,
        bid: Option<(Money, Option<usize>)>,
        events: &mut Vec<NewEvent>,
    ) {
        let p = a.actor;
        if let Some((price, site)) = bid {
            a.leader = Some(p);
            a.high = price;
            a.site = site;
            self.announce(
                events,
                "bid",
                Some(p),
                format!("{} 出价 {price}。", self.name(p)),
            );
        } else {
            a.bidders.retain(|&q| q != p);
            self.announce(
                events,
                "pass_bid",
                Some(p),
                format!("{} 退出本次拍卖。", self.name(p)),
            );
        }
        if let Some(q) = (1..=self.people.len())
            .map(|i| (p + i) % self.people.len())
            .find(|q| a.bidders.contains(q) && Some(*q) != a.leader)
        {
            a.actor = q;
            self.stage = Stage::Auction(a);
            return;
        }
        self.stage = Stage::Busy;
        if let Some(winner) = a.leader {
            self.people[winner].cash -= a.high;
            let c = match a.item {
                Item::Land(c) => {
                    self.lots[c].owner = Some(winner);
                    c
                }
                Item::Building { .. } => {
                    let c = a.site.unwrap();
                    self.lots[c].costs.push(a.high);
                    c
                }
            };
            self.announce(
                events,
                "auction_sold",
                Some(winner),
                format!(
                    "{} 以 {} 赢得{}的{}。",
                    self.name(winner),
                    a.high,
                    NAMES[c],
                    if matches!(a.item, Item::Land(_)) {
                        "地契"
                    } else {
                        "建筑"
                    }
                ),
            );
            events.last_mut().unwrap().payload["cell"] = c.into();
        } else {
            self.announce(
                events,
                "auction_unsold",
                None,
                "全员弃标，标的留在银行。".into(),
            );
        }
    }
    pub fn buy_building(&mut self, p: Seat, c: usize, events: &mut Vec<NewEvent>) {
        let hotel = self.lots[c].costs.len() == self.mode.houses();
        let (h, t) = self.stock();
        let rivals = (0..self.people.len())
            .any(|q| q != p && !self.people[q].out && !self.sites(q, hotel).is_empty());
        if rivals && (if hotel { t } else { h }) == 1 {
            self.schedule([Task::Resume(self.stage.clone())]);
            self.start_auction(Item::Building { hotel });
            let Stage::Auction(a) = self.stage.clone() else {
                unreachable!()
            };
            let initial = Auction { actor: p, ..a };
            self.auction_step(
                initial,
                Some((deed(c).unwrap().building(), Some(c))),
                events,
            );
            self.announce(
                events,
                "building_auction",
                Some(p),
                "银行只余最后一件此类建筑，所有可建造席位参与竞拍。".into(),
            );
        } else {
            let price = deed(c).unwrap().building();
            self.people[p].cash -= price;
            self.lots[c].costs.push(price);
            self.announce(
                events,
                "building_bought",
                Some(p),
                format!(
                    "{} 在{}建造{}，支付 {price}。",
                    self.name(p),
                    NAMES[c],
                    if hotel { "旅馆" } else { "房屋" }
                ),
            );
            events.last_mut().unwrap().payload["cell"] = c.into();
        }
    }
    pub fn sell_buildings(&mut self, p: Seat, c: usize, group: bool, events: &mut Vec<NewEvent>) {
        let proceeds = if group {
            self.group(c)
                .iter()
                .map(|&i| self.lots[i].costs.drain(..).map(|n| n / 2).sum::<Money>())
                .sum()
        } else {
            self.lots[c].costs.pop().unwrap() / 2
        };
        self.people[p].cash += proceeds;
        self.announce(
            events,
            "buildings_sold",
            Some(p),
            format!(
                "{} 出售{}{}，收回 {proceeds}。",
                self.name(p),
                NAMES[c],
                if group {
                    "同组全部建筑"
                } else {
                    "的一层建筑"
                }
            ),
        );
    }
    pub fn turn_purchase(&self, p: Seat) -> Option<(Seat, usize, Money)> {
        if !matches!(self.stage, Stage::End) || p != self.turn {
            return None;
        }
        self.suggested_purchase(p)
    }
    /// 按实际库存逐项核销，同名出狱卡可重复，单张地契不可重复。
    pub fn parse_deal(&self, from: Seat, data: &Value) -> Result<Deal, &'static str> {
        // 席位和金额先由当前动作规格检查，不能用索价探测对手余额。
        let to = data["seat"].as_u64().unwrap() as Seat;
        let cash = data["cash"].as_i64().unwrap();
        let assets = |owner, key: &str| {
            let mut available = self.assets(owner);
            let mut ids = vec![];
            if let Some(value) = data.get(key) {
                let list = value
                    .as_str()
                    .filter(|s| s.chars().count() <= 512)
                    .ok_or("请填写有效资产清单")?;
                for name in list
                    .split(['、', ',', '，'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let index = available
                        .iter()
                        .position(|&id| asset_name(id) == name || id.to_string() == name)
                        .ok_or("请核对资产名称、归属、数量及同组建筑")?;
                    ids.push(available.remove(index));
                }
            }
            ids.sort_unstable();
            Ok::<_, &'static str>(ids)
        };
        let give = assets(from, "give")?;
        let take = assets(to, "take")?;
        if give.is_empty() && take.is_empty() {
            return Err("请至少选择一张地契或出狱卡");
        }
        let counters = if let Stage::Reply(old) = &self.stage {
            if old.take == give && old.give == take && old.cash == -cash {
                return Err("请修改金额或资产后再还价");
            }
            old.counters + 1
        } else {
            0
        };
        Ok(Deal {
            from,
            to,
            give,
            take,
            cash,
            counters,
        })
    }
    /// 以公开产权寻找有助集齐色组的现金报价，收件人保留拒绝权。
    pub fn suggested_purchase(&self, buyer: Seat) -> Option<(Seat, usize, Money)> {
        if self.suggested_this_turn {
            return None;
        }
        (0..CELLS)
            .filter_map(|c| {
                let lot = &self.lots[c];
                let seller = lot.owner?;
                let d = deed(c)?;
                let group = group_cells(d.group()?);
                let price = d.price + d.price / 2;
                if seller == buyer
                    || lot.mortgaged
                    || !self.unbuilt_group(c)
                    || self.people[buyer].cash < price + 100
                {
                    return None;
                }
                let count = |p| {
                    group
                        .iter()
                        .filter(|&&i| self.lots[i].owner == Some(p))
                        .count()
                };
                let own = count(buyer);
                (own > 0 && own >= count(seller)).then_some((
                    (own + 1 == group.len(), own, d.price),
                    seller,
                    c,
                    price,
                ))
            })
            .max_by_key(|x| x.0)
            .map(|(_, seller, c, price)| (seller, c, price))
    }
    fn hand_over(&mut self, from: Seat, to: Seat, asset: usize, tasks: &mut Vec<Task>) {
        if asset < CELLS {
            self.lots[asset].owner = Some(to);
            if self.lots[asset].mortgaged {
                tasks.push(Task::ReceiveMortgage(to, asset));
            }
        } else {
            let i = self.people[from]
                .passes
                .iter()
                .position(|&n| n as usize == asset)
                .unwrap();
            let face = self.people[from].passes.remove(i);
            self.people[to].passes.push(face);
        }
    }
    pub fn can_accept(&self, d: &Deal) -> bool {
        let owns = |p, items: &[usize]| {
            let mut a = self.assets(p);
            items.iter().all(|item| {
                if let Some(i) = a.iter().position(|v| v == item) {
                    a.remove(i);
                    true
                } else {
                    false
                }
            })
        };
        !self.people[d.from].out
            && !self.people[d.to].out
            && self.people[d.from].cash >= d.cash
            && self.people[d.to].cash >= -d.cash
            && owns(d.from, &d.give)
            && owns(d.to, &d.take)
    }
    pub fn accept(&mut self, d: Deal, events: &mut Vec<NewEvent>) {
        let mut tasks = vec![];
        self.people[d.from].cash -= d.cash;
        self.people[d.to].cash += d.cash;
        for n in d.give.iter().copied() {
            self.hand_over(d.from, d.to, n, &mut tasks);
        }
        for n in d.take.iter().copied() {
            self.hand_over(d.to, d.from, n, &mut tasks);
        }
        self.announce(
            events,
            "deal_accepted",
            Some(d.to),
            format!("{} 与{}完成交易。", self.name(d.from), self.name(d.to)),
        );
        self.stage = Stage::Busy;
        self.schedule(tasks);
    }
}
