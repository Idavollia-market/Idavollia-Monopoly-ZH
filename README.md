# 地产大亨 · 中国城市版

请使用支持行动浮条的新版客户端。面板选择只会预填草稿，请在底部浮条确认或取消。

2–8 人。每席从 1500 元起步，沿四十格棋盘买地、竞拍、收租和交易。经典局以最后一位未破产者为胜。无需 AI 主持。

## 存档与规则依据

本插件使用 TTS 工坊存档 `3460058564` 的棋盘、28 张地契、两枚六面骰、19 种棋子、32 栋房屋和 12 间旅馆。本版保留格号、色组与结算数据，替换地名与棋子。每副事件牌按存档实际的 `DeckIDs` 配置，共 46 张机会和 68 张公益金。同图牌保留原张数，出狱卡在使用后回到来源牌堆底。

随包西班牙文《MONOPOLY》规则第 2–5 页用于先手、移动、地租、竞拍、所得税和监狱，第 5–7 页用于建筑、抵押、交易与破产，第 8 页用于短局。随包中文 PDF 讲解另一款卡牌游戏《地产大亨：交易》。

## 本版采用的裁定

- 地段按中国城市和铁路命名，价格取棋盘，地租、建造与抵押金额取存档地契。例如上海陆家嘴三房租金为 400、旅馆为 200，成昆铁路集齐四条的租金为 100，铁路地契抵押值为 200。点棋盘上的地段可读到与结算一致的明细。
- 银行在落点自动收租。所得税依规则书保留固定 200 或总资产 10% 的选择。利息与百分比税款向上取整，建筑按实际建价的一半回购，不足一元舍去。
- 公益金中的街区维修按牌面“每个玩家的房子和酒店”统计全桌建筑，向银行缴纳每房 40、每旅馆 115。机会中的维修只统计本人建筑。公益金第 93 号面另写“下一次通过终点不获得工资”，会扣去入狱后的下一次起点工资。
- 建筑按件办理。最后一件同时有其他可建造席位时，以申请者愿付的地契建价起拍。其他席位可加价并选择自己的建造地段。
- 点「发起交易」或从地契详情收购、出售。在双栏中勾选双方地契和出狱卡，在付款一侧填入金额，支持按地契原价、120%、150% 估价。编辑不消耗行动，点击发送后在底部浮条确认一次。交易后的预计余额不含抵押利息和待清偿款项。
- 报价只有双方和获授权的全知视角可见。对方可接受、拒绝或还价，最多合计还价 3 次。只有接受才交割。AI 可在自己的回合主动报价。使用标准行动浮条的房客可直接填入资产名称或编号，多项用顿号分隔。现金差额正数表示自己付款，负数表示收款。
- 高级房规「允许回合外银行业务」默认关闭。开启后，当前玩家可在掷骰前或回合结束前邀请他人办理银行业务。受邀者可以建房、卖房、抵押、赎回或发起交易，办毕后交还回合。关闭此选项仍可正常发起和回应交易。
- 短局按原规则发两张付费地契、同组每地三房升旅馆，第二人破产后按资产结算。另提供 8、16、32 个完整轮次的约定局，把规则书的限时玩法换算为可确定回放的轮数。经典局和短局均没有轮数截止。

## 中国城市典藏版 0.6.1

导入 `dist/monopoly_zh-0.6.1.atp` 后新建房间，选择 v0.6.1。旧房间和复盘仍使用开局时绑定的版本。支持 2–8 人和 Schema 1.3。房主在建房时选择玩法和高级房规。等候房自动分配不重复的棋子，玩家可在本人席位更换。开局直接由掷骰比点的胜者行动。

- 联机玩家需安装与房主相同版本的插件。棋盘左栏显示席位与位置，右栏集中放置当前行动、银行业务、地契和最近事件。
- 「全桌产权」列出各地的建筑与抵押状态、银行库存和牌堆张数。拍卖期间额外显示竞拍进度。
- 点地块查看归属、价格和租金。办理银行业务时可直接点选符合条件的地块。点席位可查看该棋子所在位置。窄屏可滚动棋盘，使用顶部「放大棋盘」查看细节。
- 在「个人物资」中按席位查看公开持牌。查看自己时可见购地余额、还款缺口、抵押所得和增建前后的租金。现金与尚未成交的交易按查看权限显示。
- 掷骰、逐格跳动、抽牌、付款、购地和建造使用引擎事件驱动。可跳过连续移动，开启系统减少动态效果后直接显示结果。动画不影响结算。
- 四角及相邻地段的棋子停在各自格内。多人同格时分开排列，棋子从自己的位置起跳并落在对应空位。
- 棋盘地名以 `src/catalog.rs` 为准。地契、指定地名的事件牌、AI 地段表及个人物资图集使用同一套名称。未更改的牌面沿用项目素材，原游戏与原素材的权利归各自权利人。

### 新绘素材

以下为内置 ImageGen 生成素材的制作说明与提示词要点。正式界面由 `ui_bundle/board.js`、`board.css`、`deed.css` 和 `animations.js` 组合绘制。文字和数值使用独立图层。静态全图及 28 张地契存放在 `assets/`，运行时图片均在 `ui_bundle/assets/`，无需联网。

- 封面 `assets/cover.webp` 采用横版手绘构图。礼帽熊猫在画面右侧展示三张地契，桌面摆放抱竹熊猫棋子、骰子、房屋和旅馆。左侧以黄浦江晚景为客户端标题留出空间，画面不印文字。
- 标题采用透明底横幅，红漆金边、白色立体「地产大亨」四字，原创礼帽熊猫手持钞票和怀表。输出 `board.webp`，斜置角度由样式控制。木框与桌布取自预览图，分别制成 `rim.webp` 和 `felt.webp`。
- 纸面采用浅薄荷绿钞票纸纹，角落有淡色山水、亭台和城市天际线，中间留白，输出 `paper.webp`。
- 透明底 6 列 4 行地标图集采用复古邮票线刻与水彩设色，按棋盘顺序绘制大理古城至上海陆家嘴，各图独立、无字、无边框。以格号命名为 `city-*.webp`，长城水印为 `wall.webp`。
- 透明底 4 列 4 行图标按行依次为房屋、旅馆、公益金牌、机会牌，停车、铁栏、警卫、起点，宝箱、税袋、钻戒、金币，蒸汽列车、高铁、电厂、水厂。使用同一套手绘描线、金色细节和俯视透视。
- 棋子图集取前 19 枚，与原有编号一一对应，分别保存在 `assets/` 和 `ui_bundle/assets/` 下的 `pawn-0.webp` 至 `pawn-18.webp`。

**棋子提示词**

Use case: stylized-concept. Transparent PNG sprite sheet of exactly TWENTY original miniature tabletop game pieces, a perfectly regular 5 columns x 4 rows grid, aspect ratio 5:4 landscape. Each cell contains ONE centered, wholly isolated cute collectible figurine, identical scale, occupies 75% of cell, generous completely transparent gaps between figures, no overlaps, no lines, no text. Charming polished handpainted glossy ceramic chibi animal mascots facing forward, big expressive eyes, crisp chunky bold dark outline, strong recognizable silhouette at small size, bright distinct jewel colors, on tiny round gold coin plinths. Chinese folk art details, tiny gold accents. Row 1 left to right: black white panda holding bamboo, orange striped tiger cub, white rabbit with red scarf, jade green Chinese dragon, bright red fox. Row 2: little golden monkey, red crowned crane, fluffy brown yak, yellow lucky cat, turquoise peacock. Row 3: pink pig, golden antlered deer, cream ram, blue mythical qilin, red rooster. Row 4: brown horse, emerald snake, grey mouse, tan puppy, golden koi fish. Strictly aligned, each row five separate characters. No clipping, no extra props, no background or ground shadows.
