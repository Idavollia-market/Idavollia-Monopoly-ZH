//! 对照存档检查组件数、产权和资金流，验证多视角裁剪、确定性与完整对局。

use crate::{Monopoly, board, catalog::*, state::*, view};
use plugin_sdk::{AtpPlugin, PluginRng, abi::*};
use serde_json::{Value, json};

struct Seed(u64);
impl PluginRng for Seed {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}
struct Dice([u8; 2], usize);
impl PluginRng for Dice {
    fn next_u64(&mut self) -> u64 {
        let v = self.0[self.1];
        self.1 += 1;
        60 + v as u64 - 1
    }
}
fn initial(n: usize) -> InitGameInput {
    let mut players: Vec<_> = (1..=n)
        .map(|i| RoomPlayer {
            id: format!("p{i}"),
            seat_no: i as u32,
            display_name: format!("玩家{i}"),
            player_type: PlayerType::Ai,
        })
        .collect();
    players.push(RoomPlayer {
        id: "gm".into(),
        seat_no: 0,
        display_name: "主持".into(),
        player_type: PlayerType::Gm,
    });
    InitGameInput {
        players,
        room_id: "test".into(),
        config: json!({}),
        rng_seed: 1,
    }
}
fn fresh(n: usize) -> Board {
    let mut b = board(
        &Monopoly
            .init_game(initial(n), &mut Seed(7))
            .unwrap()
            .state
            .data,
    )
    .unwrap();
    b.turn = 0;
    b.start = 0;
    b.stage = Stage::Roll;
    for (i, v) in b.people.iter_mut().enumerate() {
        v.token = Some(i);
    }
    b
}
fn cmd(id: &str, data: Value) -> GameAction {
    GameAction {
        action_type: id.into(),
        payload: data,
        expected_phase_seq: None,
        client_req_id: None,
    }
}
fn act(b: &mut Board, id: &str, data: Value) -> Vec<NewEvent> {
    let actor = b.people[b.actor().unwrap()].seat.actor_id.clone();
    b.apply(&actor, &cmd(id, data), &mut Seed(23)).unwrap()
}
fn allowed(b: &Board, id: &str, data: Value) -> bool {
    b.actor()
        .is_some_and(|p| b.check(&b.people[p].seat.actor_id, &cmd(id, data)).is_ok())
}
fn pair_roll(b: &mut Board, dice: [u8; 2]) -> Vec<NewEvent> {
    let actor = b.people[b.turn].seat.actor_id.clone();
    b.apply(&actor, &cmd("roll", json!({})), &mut Dice(dice, 0))
        .unwrap()
}
fn watcher(p: &str, access: ViewerAccess) -> ViewerContext {
    ViewerContext {
        viewer_id: p.into(),
        role_id: None,
        team_id: None,
        access,
    }
}

#[test]
fn table_matches_workshop_and_invalid_seats_are_rejected() {
    let a = Monopoly.init_game(initial(8), &mut Seed(1)).unwrap();
    let b = board(&a.state.data).unwrap();
    assert_eq!(b.people.len(), 8);
    assert_eq!(b.decks[0].len(), 68);
    assert_eq!(b.decks[1].len(), 46);
    for (i, d) in b.decks.iter().enumerate() {
        for face in deck(i == 1) {
            assert_eq!(d.iter().filter(|&&f| f == face).count(), 2);
        }
    }
    assert_eq!((0..40).filter(|&c| deed(c).is_some()).count(), 28);
    assert_eq!(b.stock(), (32, 12));
    assert!(b.people.iter().all(|p| p.cash == 1500));
    assert!(Monopoly.init_game(initial(9), &mut Seed(1)).is_err());
    assert!(Monopoly.init_game(initial(1), &mut Seed(1)).is_err());
    let mut i = initial(2);
    i.players[0].seat_no = 0;
    assert!(Monopoly.init_game(i, &mut Seed(1)).is_err());
    let mut i = initial(2);
    i.players[1].seat_no = 1;
    assert!(Monopoly.init_game(i, &mut Seed(1)).is_err());
    let mut i = initial(2);
    i.players[1].id = "p1".into();
    assert!(Monopoly.init_game(i, &mut Seed(1)).is_err());
}
#[test]
fn three_doubles_jail_salary_and_release() {
    let mut b = fresh(2);
    b.people[0].pos = 39;
    pair_roll(&mut b, [1, 1]);
    assert_eq!(b.people[0].cash, 1700);
    assert_eq!(b.people[0].pos, 1);
    act(&mut b, "buy", json!({}));
    assert!(matches!(b.stage, Stage::Roll));
    pair_roll(&mut b, [1, 1]);
    act(&mut b, "buy", json!({}));
    pair_roll(&mut b, [6, 6]);
    assert_eq!(b.people[0].jail, Some(0));
    assert_eq!(b.people[0].pos, 10);
    b.stage = Stage::Roll;
    pair_roll(&mut b, [3, 3]);
    assert_eq!(b.people[0].jail, None);
    act(&mut b, "buy", json!({}));
    assert!(matches!(b.stage, Stage::End));
    assert_eq!(b.doubles, 0);
    b.people[0].pos = 10;
    b.people[0].jail = Some(2);
    b.stage = Stage::Roll;
    let balance = b.people[0].cash;
    pair_roll(&mut b, [1, 2]);
    assert_eq!(b.people[0].cash, balance - 50);
    assert_eq!(b.people[0].pos, 13);
}
#[test]
fn declining_buyer_can_win_and_double_rent_uses_landed_deed() {
    let mut b = fresh(3);
    b.stage = Stage::Buy(5);
    b.todo.push_back(Task::AfterRoll { extra: false });
    act(&mut b, "auction", json!({}));
    let view = b.view(watcher("public", ViewerAccess::Spectator));
    let ui = serde_json::to_value(&view.ui_directives).unwrap();
    let side = &ui[0]["root"]["children"][1]["children"];
    assert_eq!(side.as_array().unwrap().len(), 2);
    assert_eq!(side[0]["content"]["panel_id"], "auction");
    assert_eq!(side[1]["content"]["panel_id"], "ownership");
    act(&mut b, "bid", json!({"price":42}));
    assert!(!allowed(&b, "bid", json!({"price":42})));
    assert!(!allowed(&b, "bid", json!({"price":999999})));
    act(&mut b, "pass", json!({}));
    act(&mut b, "pass", json!({}));
    assert_eq!(b.lots[5].owner, Some(0));
    assert_eq!(b.people[0].cash, 1458);
    for c in [15, 25, 35] {
        b.lots[c].owner = Some(0);
    }
    assert_eq!(b.rent(5, true), 200);
    assert_eq!(b.rent(25, true), 300);
    b.lots[5].mortgaged = true;
    assert_eq!(b.rent(5, true), 0);
}
#[test]
fn houses_are_even_hotel_returns_houses_and_short_game_uses_three() {
    for (mode, limit) in [(Mode::Classic, 4), (Mode::Short, 3)] {
        let mut b = fresh(2);
        b.mode = mode;
        b.lots[1].owner = Some(0);
        b.lots[3].owner = Some(0);
        assert_eq!(b.rent(1, false), 4);
        b.lots[3].mortgaged = true;
        assert_eq!(b.rent(1, false), 4);
        assert!(!b.can_build(0, 1));
        b.lots[3].mortgaged = false;
        for _ in 0..limit {
            let view = b.view(watcher("p1", ViewerAccess::Player));
            assert_eq!(view.private_state["build"][0][4], false);
            act(&mut b, "build", json!({"asset":1}));
            assert!(!allowed(&b, "build", json!({"asset":1})));
            act(&mut b, "build", json!({"asset":3}));
        }
        let view = b.view(watcher("p1", ViewerAccess::Player));
        assert_eq!(view.private_state["build"][0][4], true);
        act(&mut b, "build", json!({"asset":1}));
        assert_eq!(b.stock(), (32 - limit, 11));
        assert_eq!(b.rent(1, false), 250);
        assert!(!allowed(&b, "mortgage", json!({"asset":1})));
        act(&mut b, "sell", json!({"asset":1}));
        assert_eq!(b.stock(), (32 - 2 * limit, 12));
        act(&mut b, "sell_group", json!({"asset":1}));
        assert_eq!(b.stock(), (32, 12));
        assert!(allowed(&b, "mortgage", json!({"asset":3})));
    }
}
#[test]
fn last_house_has_a_real_auction_and_awards_the_winners_site() {
    let mut b = fresh(3);
    for c in [1, 3] {
        b.lots[c].owner = Some(0);
    }
    for c in [37, 39] {
        b.lots[c].owner = Some(1);
    }
    for (c, n) in [
        (6, 4),
        (8, 4),
        (9, 4),
        (11, 4),
        (13, 4),
        (14, 4),
        (16, 3),
        (18, 2),
        (19, 2),
    ] {
        b.lots[c].owner = Some(2);
        b.lots[c].costs = vec![50; n];
    }
    assert_eq!(b.stock().0, 1);
    act(&mut b, "build", json!({"asset":1}));
    assert_eq!(b.actor(), Some(1));
    act(&mut b, "bid", json!({"price":80,"site":37}));
    act(&mut b, "pass", json!({}));
    act(&mut b, "pass", json!({}));
    assert_eq!(b.stock().0, 0);
    assert_eq!(b.lots[37].costs, [80]);
    assert_eq!(b.people[1].cash, 1420);
    assert!(matches!(b.stage, Stage::Roll));
}
#[test]
fn trades_are_consensual_repeatable_and_charge_mortgage_interest() {
    let mut b = fresh(2);
    b.lots[1].owner = Some(0);
    b.lots[3].owner = Some(1);
    b.lots[1].mortgaged = true;
    b.people[0].passes = vec![88, 88];
    assert!(!allowed(
        &b,
        "trade",
        json!({"seat":1,"give":"1、88、88、88","cash":27})
    ));
    act(
        &mut b,
        "trade",
        json!({"seat":1,"give":"大理古城、88、88","take":"丽江古城","cash":27}),
    );
    assert_eq!(b.lots[1].owner, Some(0));
    assert!(!b.check("p1", &cmd("accept", json!({}))).is_ok());
    act(&mut b, "accept", json!({}));
    assert!(matches!(b.stage, Stage::Transfer { seat: 1, cell: 1 }));
    act(&mut b, "keep", json!({}));
    assert_eq!(b.people[1].cash, 1524);
    assert_eq!(b.lots[3].owner, Some(0));
    assert_eq!(b.people[1].passes, [88, 88]);
    assert!(b.lots[1].mortgaged);
    b.turn = 1;
    act(&mut b, "redeem", json!({"asset":1}));
    assert_eq!(b.people[1].cash, 1491);
    act(&mut b, "trade", json!({"seat":0,"give":"88","cash":-8000}));
    assert!(!allowed(&b, "accept", json!({})));
    act(&mut b, "decline", json!({}));
    assert_eq!(b.people[1].passes.len(), 2);
}
#[test]
fn debt_can_be_funded_and_bankruptcy_reauctions_bank_property() {
    let mut b = fresh(3);
    b.people[0].cash = 15;
    b.lots[5].owner = Some(0);
    b.stage = Stage::Debt {
        from: 0,
        to: Some(1),
        amount: 210,
    };
    b.todo.push_back(Task::AfterRoll { extra: false });
    assert!(!allowed(&b, "bankrupt", json!({})));
    act(&mut b, "mortgage", json!({"asset":5}));
    assert_eq!(b.people[0].cash, 5);
    assert_eq!(b.people[1].cash, 1710);
    assert!(b.lots[5].mortgaged);
    b.stage = Stage::Debt {
        from: 0,
        to: None,
        amount: 300,
    };
    b.todo.push_back(Task::AfterRoll { extra: false });
    act(&mut b, "bankrupt", json!({}));
    assert!(b.people[0].out);
    assert!(!b.lots[5].mortgaged);
    assert_eq!(b.actor(), Some(1));
    act(&mut b, "bid", json!({"price":1}));
    act(&mut b, "pass", json!({}));
    assert_eq!(b.lots[5].owner, Some(1));
    assert_eq!(b.turn, 1);
}
#[test]
fn every_event_face_resolves_and_circulates_except_held_passes() {
    for face in deck(false).into_iter().chain(deck(true)) {
        let mut b = fresh(3);
        let pile = usize::from(face >= 120);
        let c = if pile == 1 { 7 } else { 17 };
        let i = b.decks[pile].iter().position(|&n| n == face).unwrap();
        b.decks[pile].swap(0, i);
        b.people[0].pos = c;
        b.stage = Stage::Busy;
        b.schedule([
            Task::Land { double_rent: false },
            Task::AfterRoll { extra: false },
        ]);
        let mut events = vec![];
        b.resolve(&mut events);
        assert_eq!(b.last_card, Some(face));
        assert!(!matches!(b.stage, Stage::Busy));
        if matches!(face, 88 | 116 | 125) {
            assert_eq!(b.people[0].passes, [face]);
            b.stage = Stage::Roll;
            b.people[0].jail = Some(0);
            act(&mut b, "use_pass", json!({"asset":face}));
            assert_eq!(b.decks[pile].back(), Some(&face));
        } else {
            assert_eq!(b.decks[pile].back(), Some(&face));
        }
        if face == 110 {
            assert_eq!(b.people[0].cash, 1511);
        }
        if face == 135 {
            assert_eq!(b.people[0].cash, 1400);
            assert_eq!(b.people[2].cash, 1550);
        }
    }
}
#[test]
fn chance_back_three_can_chain_into_community_chest() {
    let mut b = fresh(2);
    b.people[0].pos = 36;
    b.stage = Stage::Busy;
    b.decks[1] = [136].into();
    b.decks[0] = [86].into();
    b.schedule([
        Task::Land { double_rent: false },
        Task::AfterRoll { extra: false },
    ]);
    let mut events = vec![];
    b.resolve(&mut events);
    assert_eq!(b.people[0].cash, 1700);
    assert_eq!(b.people[0].pos, 0);
    assert_eq!(
        events
            .iter()
            .filter(|e| e.event_type == "card_drawn")
            .count(),
        2
    );
}
#[test]
fn projections_and_motion_do_not_disclose_decks_cash_or_negotiations() {
    let mut b = fresh(3);
    let events = pair_roll(&mut b, [2, 3]);
    let events = events
        .into_iter()
        .enumerate()
        .map(|(i, e)| GameEvent {
            seq: i as u64 + 1,
            created_at_ms: 0,
            event_type: e.event_type,
            actor_id: e.actor_id,
            visibility: e.visibility,
            payload: e.payload,
        })
        .collect::<Vec<_>>();
    let motion = view::presentation(&events).unwrap();
    let movement = motion
        .cues
        .iter()
        .find(|c| c.kind == MotionKind::Move)
        .unwrap();
    assert_eq!(movement.from, Some(BoardAnchor::instance("cell-0")));
    assert_eq!(movement.to, Some(BoardAnchor::instance("cell-5")));
    assert_eq!(movement.via.len(), 4);
    assert_eq!(movement.via[0], BoardAnchor::instance("cell-1"));
    b.people[0].cash = 123456789;
    b.people[0].passes = vec![88, 88];
    b.lots[1].owner = Some(0);
    act(&mut b, "trade", json!({"seat":1,"give":"1","cash":73}));
    for (id, access) in [
        ("p1", ViewerAccess::Player),
        ("p2", ViewerAccess::Player),
        ("p3", ViewerAccess::Player),
        ("p1", ViewerAccess::Spectator),
    ] {
        let v = watcher(id, access);
        let projected = b.view(v);
        assert!(projected.public_state.get("standings").is_none());
        assert!(projected.public_state["alive_ids"].is_array());
        assert!(projected.public_state.get("recent").is_none());
        assert_eq!(projected.public_state["phase_label"], "确认交易");
        assert_eq!(projected.public_state["seats"][0]["passes"], 2);
        assert!(projected.private_state.get("passes").is_none());
        assert!(
            !serde_json::to_string(&projected)
                .unwrap()
                .contains("\"decks\"")
        );
        assert_eq!(
            projected.private_state.get("deal").is_some(),
            matches!(id, "p1" | "p2") && access == ViewerAccess::Player
        );
        if access == ViewerAccess::Spectator {
            assert_eq!(projected.private_state, json!({}));
            assert!(projected.allowed_actions.is_empty());
            assert!(
                !projected
                    .ui_directives
                    .iter()
                    .any(|v| matches!(v, UiDirective::SecretDrawer { .. }))
            );
        }
        if id != "p1" || access == ViewerAccess::Spectator {
            assert!(
                !serde_json::to_string(&projected)
                    .unwrap()
                    .contains("123456789")
            );
        }
    }
    let gm_view = b.view(watcher("gm", ViewerAccess::GameMaster));
    assert_eq!(gm_view.private_state["balances"][0], 123456789);
    assert!(gm_view.private_state.get("deal").is_some());
    assert!(gm_view.allowed_actions.is_empty());
    assert_eq!(
        b.view(watcher("p2", ViewerAccess::Player)).private_state["deal"]["cash"],
        73
    );
    assert!(
        b.view(watcher("p3", ViewerAccess::Player))
            .private_state
            .get("deal")
            .is_none()
    );
    assert!(view::presentation(&[]).is_none());
}
#[test]
fn opening_has_one_board_and_rolls_immediately() {
    let game = Monopoly.init_game(initial(2), &mut Seed(7)).unwrap();
    let b = board(&game.state.data).unwrap();
    let actor = &b.people[b.actor().unwrap()].seat.actor_id;
    let view = b.view(watcher(actor, ViewerAccess::Player));
    assert_eq!(view.allowed_actions[0].action_type, "roll");
    assert!(matches!(
        view.ui_directives.as_slice(),
        [UiDirective::Layout { .. }, UiDirective::SecretDrawer { .. }]
    ));
    let observer = b.view(watcher("public", ViewerAccess::Spectator));
    assert!(matches!(
        observer.ui_directives.as_slice(),
        [UiDirective::Layout { .. }]
    ));
}

#[test]
fn single_board_keeps_actions_and_private_drawer_without_table() {
    let mut b = fresh(3);
    b.lots[5].owner = Some(0);
    b.stage = Stage::Reply(Deal {
        counters: 0,
        from: 0,
        to: 1,
        give: vec![5],
        take: vec![],
        cash: 27,
    });
    for (id, access) in [
        ("p1", ViewerAccess::Player),
        ("p2", ViewerAccess::Player),
        ("p3", ViewerAccess::Player),
        ("public", ViewerAccess::Spectator),
        ("god", ViewerAccess::AuthorizedReplay),
    ] {
        let v = b.view(watcher(id, access));
        let directives = serde_json::to_value(&v.ui_directives).unwrap();
        let items = directives.as_array().unwrap();
        assert_eq!(
            items[0]["root"]["children"][0]["content"],
            json!({"component":"sandbox_panel","panel_id":"board"})
        );
        let side = &items[0]["root"]["children"][1]["children"];
        assert_eq!(side.as_array().unwrap().len(), 1);
        assert_eq!(side[0]["content"]["panel_id"], "ownership");
        let mut expected = vec!["layout"];
        if id == "p2" {
            assert!(v.allowed_actions.iter().any(|a| a.action_type == "decline"));
            assert!(v.allowed_actions.iter().any(|a| a.action_type == "accept"));
        } else {
            assert!(v.allowed_actions.is_empty());
        }
        if access != ViewerAccess::Spectator {
            expected.push("secret_drawer");
        }
        assert_eq!(
            items
                .iter()
                .map(|item| item["component"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(
            v.private_state.get("deal").is_some(),
            matches!(id, "p1" | "p2" | "god")
        );
    }
}

#[test]
fn schema_1_3_layout_tree_holds_across_phases_and_endgame() {
    let mut b = fresh(2);
    for stage in [
        Stage::Roll,
        Stage::Buy(1),
        Stage::Tax,
        Stage::End,
        Stage::Over,
    ] {
        b.stage = stage;
        for (id, access, has_drawer) in [
            ("p1", ViewerAccess::Player, true),
            ("spectator", ViewerAccess::Spectator, false),
            ("gm", ViewerAccess::GameMaster, true),
        ] {
            let v = b.view(watcher(id, access));
            let ui = serde_json::to_value(&v.ui_directives[0]).unwrap();
            let children = &ui["root"]["children"];
            assert_eq!(ui["component"], "layout");
            assert_eq!(children[0]["content"]["panel_id"], "board");
            assert_eq!(children[0]["height"], "auto");
            assert_eq!(
                children[1]["children"][0]["content"]["panel_id"],
                "ownership"
            );
            assert_eq!(v.ui_directives.len(), if has_drawer { 2 } else { 1 });
            if has_drawer {
                assert!(matches!(
                    v.ui_directives[1],
                    UiDirective::SecretDrawer { .. }
                ));
            }
        }
    }
}

#[test]
fn holdings_follow_their_owner_across_turns_and_update_after_using_a_pass() {
    let mut b = fresh(3);
    b.lots[5].owner = Some(0);
    b.lots[5].mortgaged = true;
    b.lots[1].owner = Some(1);
    b.lots[1].costs = vec![50; 2];
    b.people[1].cash = 780;
    b.people[1].passes = vec![125, 88, 116, 88];
    for turn in [0, 1, 2] {
        b.turn = turn;
        for (id, access, cash) in [
            ("p1", ViewerAccess::Player, Some(1500)),
            ("p2", ViewerAccess::Player, Some(780)),
            ("audience", ViewerAccess::Spectator, None),
        ] {
            let viewer = watcher(id, access);
            let view = b.view(viewer.clone());
            assert_eq!(view.viewer_id, id);
            assert_eq!(view.private_state["cash"].as_i64(), cash);
            assert!(view.private_state.get("balances").is_none());
            assert_eq!(
                view.public_state["lots"],
                json!([[1, 1, 2, false], [5, 0, 0, true]])
            );
            let seats = &view.public_state["seats"];
            assert!(seats[0].get("held_passes").is_none());
            assert!(seats[2].get("held_passes").is_none());
            let hand = &seats[1]["held_passes"];
            assert_eq!(hand.as_array().unwrap().len(), 3);
            for (i, face) in [88, 116, 125].into_iter().enumerate() {
                assert_eq!(hand[i]["face"], face);
                assert_eq!(hand[i]["detail"], event_card(face).0);
            }
            assert!(hand[0]["label"].as_str().unwrap().ends_with("× 2"));
        }
    }
    b.turn = 1;
    b.people[1].pos = 10;
    b.people[1].jail = Some(0);
    act(&mut b, "use_pass", json!({"asset":88}));
    let view = b.view(watcher("p1", ViewerAccess::Player));
    let card = &view.public_state["seats"][1]["held_passes"][0];
    assert_eq!(card["face"], 88);
    assert!(card["label"].as_str().unwrap().ends_with("× 1"));
}
#[test]
fn banking_invites_are_opt_in_and_independent_of_trading() {
    let schema: Value = serde_json::from_str(include_str!("../config_schema.json")).unwrap();
    let flag = &schema["properties"]["allow_off_turn_banking"];
    assert_eq!(flag["default"], false);
    assert_eq!(flag["x-advanced"], true);
    let start = |config| {
        let mut input = initial(3);
        input.config = config;
        Monopoly.init_game(input, &mut Seed(7))
    };
    assert!(start(json!({"allow_off_turn_banking":"false"})).is_err());
    for config in [json!({}), json!({"allow_off_turn_banking":false})] {
        let mut b = board(&start(config).unwrap().state.data).unwrap();
        b.turn = 0;
        b.lots[1].owner = Some(1);
        for stage in [Stage::Roll, Stage::End] {
            b.stage = stage;
            let v = b.view(watcher("p1", ViewerAccess::Player));
            assert_eq!(v.public_state["allow_off_turn_banking"], false);
            assert!(!v.allowed_actions.iter().any(|a| a.action_type == "desk"));
            assert!(!allowed(&b, "desk", json!({"seat":1})));
            assert!(
                v.allowed_actions
                    .iter()
                    .any(|a| { a.action_type == "trade" && a.label == "发起交易" })
            );
        }
        act(&mut b, "trade", json!({"seat":1,"cash":80,"take":"1"}));
        assert_eq!(b.actor(), Some(1));
        assert_eq!(b.lots[1].owner, Some(1));
        act(&mut b, "accept", json!({}));
        assert_eq!(b.lots[1].owner, Some(0));
        assert!(matches!(b.stage, Stage::End));
    }
}

#[test]
fn invited_player_can_manage_assets_and_return_the_original_turn() {
    let mut input = initial(3);
    input.config = json!({"allow_off_turn_banking":true});
    let mut b = board(&Monopoly.init_game(input, &mut Seed(7)).unwrap().state.data).unwrap();
    b.turn = 0;
    b.lots[1].owner = Some(1);
    for stage in [Stage::Roll, Stage::End] {
        let original = stage.labels();
        b.stage = stage;
        assert!(!allowed(&b, "desk", json!({"seat":0})));
        act(&mut b, "desk", json!({"seat":1}));
        assert_eq!(b.actor(), Some(1));
        assert!(!allowed(&b, "desk", json!({"seat":2})));
        assert!(allowed(&b, "mortgage", json!({"asset":1})));
        act(&mut b, "trade", json!({"seat":2,"cash":-80,"give":"1"}));
        act(&mut b, "decline", json!({}));
        assert!(matches!(b.stage, Stage::Desk(1)));
        act(&mut b, "close_desk", json!({}));
        assert_eq!(b.actor(), Some(0));
        assert_eq!(b.stage.labels(), original);
    }
}

#[test]
fn ai_can_offer_to_complete_a_group_once_on_its_own_turn() {
    let mut b = fresh(2);
    b.stage = Stage::End;
    b.lots[1].owner = Some(0);
    b.lots[3].owner = Some(1);
    let offer = b.fallback_action().unwrap();
    assert_eq!(offer.action_type, "trade");
    assert_eq!(offer.payload["cash"], 90);
    assert_eq!(
        b.offers()[0].wire().payload_schema["examples"][0],
        offer.payload
    );
    act(&mut b, &offer.action_type, offer.payload);
    assert_eq!(b.actor(), Some(1));
    act(&mut b, "decline", json!({}));
    assert_eq!(b.actor(), Some(0));
    assert_eq!(b.fallback_action().unwrap().action_type, "end");
    assert!(allowed(&b, "end", json!({})));
}

#[test]
fn fallback_games_finish_identically_at_both_seat_bounds() {
    for count in [2, 8] {
        for seed in 1..=5 {
            let play = || {
                let mut rng = Seed(seed);
                let mut input = initial(count);
                input.config = json!({"mode":8});
                let mut b =
                    board(&Monopoly.init_game(input, &mut rng).unwrap().state.data).unwrap();
                for _ in 0..900 {
                    if b.outcome.is_some() {
                        break;
                    }
                    let p = b.actor().unwrap();
                    let a = b.fallback_action().unwrap();
                    let id = b.people[p].seat.actor_id.clone();
                    b.apply(&id, &a, &mut rng).unwrap();
                }
                assert!(b.outcome.is_some());
                serde_json::to_value(&b).unwrap()
            };
            assert_eq!(play(), play());
        }
    }
}
#[test]
fn classic_short_and_timed_have_distinct_end_conditions() {
    let mut b = fresh(4);
    b.mode = Mode::Short;
    b.people[3].out = true;
    b.people[1].cash = 50;
    b.stage = Stage::Debt {
        from: 1,
        to: Some(2),
        amount: 400,
    };
    act(&mut b, "bankrupt", json!({}));
    assert_eq!(b.outcome.unwrap().winner_ids, ["p3"]);
    let mut b = fresh(3);
    b.mode = Mode::Classic;
    b.round = 500;
    b.turn = 2;
    b.next_turn(&mut vec![]);
    assert_eq!(b.round, 501);
    assert!(b.outcome.is_none());
    b.people[2].out = true;
    b.people[1].cash = 0;
    b.stage = Stage::Debt {
        from: 1,
        to: Some(0),
        amount: 80,
    };
    act(&mut b, "bankrupt", json!({}));
    assert_eq!(b.outcome.unwrap().winner_ids, ["p1"]);
}
#[test]
fn classic_and_short_fallback_reach_real_bankruptcies() {
    for (n, mode) in [
        (2, Mode::Classic),
        (8, Mode::Classic),
        (2, Mode::Short),
        (8, Mode::Short),
    ] {
        for seed in 1..=5 {
            let mut rng = Seed(seed);
            let mut b =
                board(&Monopoly.init_game(initial(n), &mut rng).unwrap().state.data).unwrap();
            b.start_game(mode, &mut rng, &mut vec![]);
            for _ in 0..18000 {
                if b.outcome.is_some() {
                    break;
                }
                let p = b.actor().unwrap();
                let id = b.people[p].seat.actor_id.clone();
                let a = b.fallback_action().unwrap();
                b.apply(&id, &a, &mut rng).unwrap();
            }
            assert!(
                b.outcome.is_some(),
                "{n} 人 {mode:?} 种子 {seed}：第 {} 轮",
                b.round
            );
            assert!(b.people.iter().any(|p| p.out));
        }
    }
}
#[test]
fn delayed_salary_loss_is_spent_once() {
    let mut b = fresh(2);
    b.people[0].skip_salary = true;
    b.people[0].pos = 39;
    pair_roll(&mut b, [1, 1]);
    assert_eq!(b.people[0].cash, 1500);
    assert!(!b.people[0].skip_salary);
    act(&mut b, "buy", json!({}));
    b.people[0].pos = 39;
    pair_roll(&mut b, [1, 1]);
    assert_eq!(b.people[0].cash, 1640);
}
#[test]
fn city_names_match_prompts_and_event_destinations() {
    let guide = include_str!("../prompts/system_base.j2");
    for (i, name) in NAMES.iter().enumerate() {
        let prefix = format!("{i} {name} ");
        assert!(
            guide.lines().any(|line| line.starts_with(&prefix)),
            "{name}"
        );
    }
    for face in deck(false).into_iter().chain(deck(true)) {
        let (text, effect) = event_card(face);
        if let Effect::Advance(i) | Effect::BackTo(i) = effect {
            assert!(text.contains(NAMES[i]), "{face} {text}");
        }
    }
}
#[test]
fn sandbox_reference_agrees_with_engine() {
    let expected = view::print_reference();
    if let Ok(path) = std::env::var("MONOPOLY_EXPORT_REFERENCE") {
        std::fs::write(path, serde_json::to_vec(&expected).unwrap()).unwrap();
    } else {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui_bundle/reference.js");
        let js = std::fs::read_to_string(path).unwrap();
        let (_, data) = js.split_once("window.MonopolySpaces =").unwrap();
        let got: Value = serde_json::from_str(data.trim().trim_end_matches(';')).unwrap();
        assert_eq!(expected, got);
    }
}

#[test]
fn lobby_tokens_are_unique_and_independent_of_first_roll() {
    let run = |config: Value| {
        let mut input = initial(2);
        input.config = config;
        Monopoly
            .init_game(input, &mut Seed(13))
            .map(|result| board(&result.state.data).unwrap())
    };
    let b = run(json!({"mode":1,"__atp_seats":[{"pawn":"pawn_18"},{"pawn":"pawn_2"}]})).unwrap();
    assert_eq!(b.start, run(json!({})).unwrap().start);
    assert_eq!([b.people[0].token, b.people[1].token], [Some(18), Some(2)]);
    assert_eq!(b.lots.iter().filter(|l| l.owner.is_some()).count(), 4);
    assert!(matches!(b.stage, Stage::Roll));
    for bad in ["pawn_18", "pawn_19", "foo"] {
        assert!(run(json!({"__atp_seats":[{"pawn":"pawn_18"},{"pawn":bad}]})).is_err());
    }
    let eight = board(
        &Monopoly
            .init_game(initial(8), &mut Seed(1))
            .unwrap()
            .state
            .data,
    )
    .unwrap();
    assert_eq!(
        eight
            .people
            .iter()
            .filter_map(|p| p.token)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        8
    );
}

#[test]
fn counteroffers_swap_roles_without_changing_the_turn_or_leaking_terms() {
    let mut b = fresh(3);
    b.lots[1].owner = Some(0);
    b.lots[6].owner = Some(1);
    b.lots[8].owner = Some(1);
    for bad in [
        json!({"seat":0,"take":"1","cash":0}),
        json!({"seat":1,"cash":2}),
        json!({"seat":1,"take":"1","cash":0}),
        json!({"seat":1,"take":"6、6","cash":0}),
        json!({"seat":1,"take":"6","cash":1501}),
        json!({"seat":1,"take":[6],"cash":0}),
        json!({"seat":1,"take":"6","cash":1.5}),
        json!({"seat":1,"take":"6","cash":0,"from":1}),
    ] {
        assert!(!allowed(&b, "trade", bad));
    }
    b.lots[8].costs.push(50);
    assert!(!allowed(
        &b,
        "trade",
        json!({"seat":1,"take":"6","cash":100})
    ));
    b.lots[8].costs.clear();
    act(
        &mut b,
        "trade",
        json!({"seat":1,"give":"1","take":"成都锦里、成都春熙路","cash":120}),
    );
    assert!(!allowed(
        &b,
        "counter",
        json!({"seat":0,"give":"8、6","take":"1","cash":-120})
    ));
    assert!(!allowed(
        &b,
        "counter",
        json!({"seat":2,"give":"6","cash":-180})
    ));
    for (seat, cash) in [(0, -180), (1, 145), (0, -150)] {
        let terms = if seat == 0 {
            json!({"seat":seat,"give":"6","cash":cash})
        } else {
            json!({"seat":seat,"take":"6","cash":cash})
        };
        act(&mut b, "counter", terms);
        assert_eq!(b.actor(), Some(seat));
        assert_eq!(b.todo.len(), 1);
        assert_eq!(b.lots[6].owner, Some(1));
        assert_eq!(b.people[0].cash, 1500);
        assert!(
            b.view(watcher("p3", ViewerAccess::Player))
                .private_state
                .get("deal")
                .is_none()
        );
    }
    assert!(!b.offers().iter().any(|o| o.id == "counter"));
    act(&mut b, "accept", json!({}));
    assert!(matches!(b.stage, Stage::Roll));
    assert_eq!(b.actor(), Some(0));
    assert_eq!(b.lots[6].owner, Some(0));
    assert_eq!(b.lots[8].owner, Some(1));
    assert_eq!((b.people[0].cash, b.people[1].cash), (1350, 1650));
}

#[test]
fn balance_and_loan_previews_are_private_and_match_settlement() {
    let mut b = fresh(2);
    let mine = watcher("p1", ViewerAccess::Player);
    let other = watcher("p2", ViewerAccess::Player);
    b.people[0].pos = 39;
    pair_roll(&mut b, [1, 1]);
    let before = b.view(mine.clone());
    assert!(
        b.view(other.clone())
            .private_state
            .get("purchase_balance")
            .is_none()
    );
    act(&mut b, "buy", json!({}));
    assert_eq!(before.private_state["purchase_balance"], b.people[0].cash);
    b.stage = Stage::Roll;
    b.lots[3].owner = Some(0);
    let preview = b.view(mine.clone());
    let option = preview.private_state["build"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v[0] == 1)
        .unwrap();
    assert_eq!(option[2], b.rent(1, false));
    assert!(b.view(other.clone()).private_state.get("build").is_none());
    act(&mut b, "build", json!({"asset":1}));
    assert_eq!(option[3], b.rent(1, false));
    let get = AgentQuery::Get {
        resource: "portfolio".into(),
        id: "portfolio-0".into(),
        cursor: None,
        limit: 1,
    };
    assert!(
        matches!(b.report(&other, get.clone()), Some(AgentQueryResult::Detail{items,..}) if items.is_empty())
    );
    assert!(
        matches!(b.report(&mine, get), Some(AgentQueryResult::Detail{items,..}) if items.len()==1)
    );
}
