//! 棋盘与地契目录。格号从起点起沿箭头递增，金额按存档的棋盘与中文地契读取。

pub(crate) type Money = i64;
pub(crate) const CELLS: usize = 40;
pub(crate) const TOKENS: [&str; 19] = [
    "迅猛龙",
    "头盔",
    "高跟鞋",
    "飞船",
    "独轮车",
    "青蛙",
    "木桶",
    "狐狸",
    "瓶子",
    "存钱罐",
    "赛车",
    "气球狗",
    "王冠",
    "水壶",
    "彩蛋",
    "飞龙",
    "企鹅",
    "狼",
    "药瓶",
];
pub(crate) const NAMES: [&str; CELLS] = [
    "起点",
    "地中海大道",
    "公益金",
    "波罗的海大道",
    "个人所得税",
    "雷丁铁路",
    "东方大道",
    "机会",
    "佛蒙特州",
    "康涅狄格大道",
    "监狱／探访",
    "圣查尔斯广场",
    "电力公司",
    "州立大道",
    "弗吉尼亚大道",
    "宾夕法尼亚铁路",
    "圣詹姆斯大道",
    "公益金",
    "田纳西大道",
    "纽约大道",
    "免费停车",
    "肯塔基大道",
    "机会",
    "印第安纳大道",
    "伊利诺伊大道",
    "B&O 铁路",
    "大西洋大道",
    "凡特诺大道",
    "自来水厂",
    "玛琳花园",
    "前往监狱",
    "太平洋大道",
    "北卡罗来纳大道",
    "公益金",
    "宾夕法尼亚大道",
    "短线铁路",
    "机会",
    "公园广场",
    "奢侈品税",
    "木板路",
];

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Street {
        group: u8,
        rents: [Money; 6],
        building: Money,
    },
    Rail,
    Utility,
}
#[derive(Clone, Copy)]
pub(crate) struct Deed {
    pub price: Money,
    pub kind: Kind,
}
impl Deed {
    pub fn mortgage(self) -> Money {
        match self.kind {
            Kind::Rail => 200,
            _ => self.price / 2,
        }
    }
    pub fn group(self) -> Option<u8> {
        if let Kind::Street { group, .. } = self.kind {
            Some(group)
        } else {
            None
        }
    }
    pub fn building(self) -> Money {
        if let Kind::Street { building, .. } = self.kind {
            building
        } else {
            0
        }
    }
}
/// 返回棋盘购价和该中文地契印刷的各级收费。
pub(crate) fn deed(cell: usize) -> Option<Deed> {
    let street = |price, group, building, rents| {
        Some(Deed {
            price,
            kind: Kind::Street {
                group,
                rents,
                building,
            },
        })
    };
    match cell {
        1 => street(60, 0, 50, [2, 10, 30, 90, 160, 250]),
        3 => street(60, 0, 50, [4, 20, 60, 180, 320, 450]),
        6 | 8 => street(100, 1, 50, [6, 30, 90, 270, 400, 550]),
        9 => street(120, 1, 50, [8, 40, 100, 300, 450, 600]),
        11 | 13 => street(140, 2, 100, [10, 50, 150, 450, 625, 750]),
        14 => street(160, 2, 50, [12, 60, 180, 500, 700, 900]),
        16 => street(180, 3, 100, [4, 70, 200, 550, 750, 950]),
        18 => street(180, 3, 50, [14, 70, 200, 550, 750, 950]),
        19 => street(200, 3, 100, [16, 80, 220, 600, 800, 1000]),
        21 | 23 => street(220, 4, 150, [18, 90, 250, 700, 875, 1050]),
        24 => street(240, 4, 150, [20, 100, 300, 750, 925, 1100]),
        26 | 27 => street(260, 5, 150, [22, 110, 330, 800, 975, 1150]),
        29 => street(280, 5, 150, [24, 120, 360, 850, 1025, 1200]),
        31 => street(300, 6, 50, [26, 130, 390, 900, 1175, 1275]),
        32 => street(300, 6, 200, [26, 130, 390, 900, 1175, 1275]),
        34 => street(320, 6, 50, [28, 150, 450, 1000, 1200, 1400]),
        37 => street(350, 7, 50, [35, 175, 500, 100, 1300, 1500]),
        39 => street(400, 7, 200, [50, 200, 600, 400, 1700, 200]),
        5 | 15 | 25 | 35 => Some(Deed {
            price: 200,
            kind: Kind::Rail,
        }),
        12 | 28 => Some(Deed {
            price: 150,
            kind: Kind::Utility,
        }),
        _ => None,
    }
}
pub(crate) fn group_cells(group: u8) -> &'static [usize] {
    match group {
        0 => &[1, 3],
        1 => &[6, 8, 9],
        2 => &[11, 13, 14],
        3 => &[16, 18, 19],
        4 => &[21, 23, 24],
        5 => &[26, 27, 29],
        6 => &[31, 32, 34],
        7 => &[37, 39],
        _ => &[],
    }
}
/// 同时持有的铁路按落点地契的租金表逐项查值。
pub(crate) fn rail_rent(cell: usize, count: usize) -> Money {
    [25, 50, 100, if cell == 5 { 100 } else { 150 }][count - 1]
}
pub(crate) fn interest(principal: Money) -> Money {
    (principal + 9) / 10
}
pub(crate) fn face_asset(face: u8) -> String {
    let art = match face {
        97 => 96,
        134 => 133,
        139 => 138,
        other => other,
    };
    format!("event_{art}")
}
/// 仅存储面种。每个存档牌号有两张实体，128 号没有进入机会牌堆。
pub(crate) fn deck(chance: bool) -> Vec<u8> {
    let range = if chance { 120..=143 } else { 86..=119 };
    range.filter(|n| *n != 128).flat_map(|n| [n, n]).collect()
}
pub(crate) enum Effect {
    Cash(Money),
    Each(Money),
    Pass,
    Jail {
        skip_salary: bool,
    },
    Advance(usize),
    BackTo(usize),
    Rail,
    Utility,
    BackThree,
    Repairs {
        house: Money,
        hotel: Money,
        all: bool,
    },
}
/// 牌面原文中的收付对象与金额在此统一解释，展示和裁决共用说明。
pub(crate) fn event_card(face: u8) -> (&'static str, Effect) {
    use Effect::*;
    match face {
        86 | 123 => ("前进到起点，领取 200", Advance(0)),
        87 => ("医生费用，支付 50", Cash(-50)),
        88 | 125 => ("免费出狱，持有至使用或交易", Pass),
        89 => ("假日基金，领取 100", Cash(100)),
        90 => ("银行利息，领取 200", Cash(200)),
        91 => ("股票收益，领取 50", Cash(50)),
        92 => ("选美获奖，领取 10", Cash(10)),
        93 => (
            "直接入狱，并跳过下一次经过起点的工资",
            Jail { skip_salary: true },
        ),
        117 | 132 => (
            "直接进入监狱，本次移动不领取起点工资",
            Jail { skip_salary: false },
        ),
        94 => ("获得 20", Cash(20)),
        95 => ("继承遗产，领取 100", Cash(100)),
        96 | 97 => ("咨询费，领取 25", Cash(25)),
        98 => (
            "街区维修，按全桌每栋房屋 40、每间旅馆 115 向银行付款",
            Repairs {
                house: 40,
                hotel: 115,
                all: true,
            },
        ),
        99 => ("医院费用，支付 100", Cash(-100)),
        100 => ("学费，支付 50", Cash(-50)),
        101 => ("今天是你的生日，每位对手付给你 10", Each(10)),
        102 | 106 => ("人寿保险，领取 100", Cash(100)),
        103 => ("前进到下一个公共事业，按该地契结算", Utility),
        104 => ("歌剧院开幕，每位对手付给你 50", Each(50)),
        105 => ("返回波罗的海大道", BackTo(3)),
        107 => ("支付罚款 10", Cash(-10)),
        108 => ("学校税，支付 150", Cash(-150)),
        109 => ("放弃金本位，领取 50", Cash(50)),
        110 => ("选美二等奖，领取 11", Cash(11)),
        111 => ("组织社区派对，领取 10", Cash(10)),
        112 => ("分发雨伞，每位对手付给你 10", Each(10)),
        113 => ("学校义卖，支付 50", Cash(-50)),
        114 => ("为猫织毛衣，领取 20", Cash(20)),
        115 => ("生日礼金，领取 10", Cash(10)),
        116 => ("救助小狗，保留一张出狱卡", Pass),
        118 => ("完成马拉松，前进到起点并领取 200", Advance(0)),
        119 => ("帮邻居打扫，领取 200", Cash(200)),
        120 => ("前进到木板路", Advance(39)),
        121 => ("前进到伊利诺伊大道，经过起点领取 200", Advance(24)),
        122 => ("银行派息，领取 50", Cash(50)),
        124 | 126 => ("前进到下一条铁路，有主且未抵押时付双倍租金", Rail),
        127 => ("前进到圣查尔斯广场，经过起点领取 200", Advance(11)),
        129 => (
            "维修自己的建筑，每栋房屋 25、每间旅馆 100",
            Repairs {
                house: 25,
                hotel: 100,
                all: false,
            },
        ),
        130 => ("前进到雷丁铁路，经过起点领取 200", Advance(5)),
        131 => ("建筑贷款到期，领取 150", Cash(150)),
        133 | 134 => ("超速罚款，支付 15", Cash(-15)),
        135 => ("当选董事会主席，向每位对手支付 50", Each(-50)),
        136 => ("退后三格，并结算落点", BackThree),
        137 => ("酒驾罚款，支付 20", Cash(-20)),
        138 | 139 => ("停车罚款，支付 15", Cash(-15)),
        140 => ("缴纳低税 12", Cash(-12)),
        141 => ("助学贷款税，支付 150", Cash(-150)),
        142 => ("圣诞基金，领取 100", Cash(100)),
        143 => ("字谜获胜，领取 100", Cash(100)),
        _ => unreachable!("牌堆只接受存档中使用的面种"),
    }
}
