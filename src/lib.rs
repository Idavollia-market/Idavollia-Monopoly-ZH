//! 地产大亨棋盘版 Track B 入口，负责席位校验、确定性状态转换与裁剪投影。

mod actions;
mod catalog;
mod economy;
mod offers;
mod settlement;
mod state;
#[cfg(test)]
mod tests;
mod view;

use plugin_sdk::{AtpPlugin, PluginRng, abi::*, export_plugin};
use serde_json::{Value, json};
use state::Board;
use std::collections::BTreeSet;

/// 地产大亨的无状态规则适配器。
#[derive(Default)]
pub struct Monopoly;

fn board(data: &Value) -> Result<Board, AbiError> {
    serde_json::from_value(data.clone()).map_err(|e| AbiError::new("invalid_state", e.to_string()))
}
fn encode(b: &Board) -> Result<Value, AbiError> {
    serde_json::to_value(b).map_err(|e| AbiError::new("state_encode", e.to_string()))
}
impl AtpPlugin for Monopoly {
    fn init_game(
        &self,
        mut input: InitGameInput,
        rng: &mut impl PluginRng,
    ) -> Result<InitGameOutput, AbiError> {
        input.players.retain(|p| p.player_type != PlayerType::Gm);
        input.players.sort_by_key(|p| p.seat_no);
        let mut ids = BTreeSet::new();
        let mut numbers = BTreeSet::new();
        if !(2..=8).contains(&input.players.len())
            || input.players.iter().any(|p| {
                p.seat_no == 0
                    || p.id.trim().is_empty()
                    || p.display_name.trim().is_empty()
                    || p.player_type == PlayerType::Npc
                    || !ids.insert(&p.id)
                    || !numbers.insert(p.seat_no)
            })
        {
            return Err(AbiError::new(
                "invalid_players",
                "需要 2–8 个编号与标识唯一且昵称非空的玩家席位",
            ));
        }
        let seats = input
            .players
            .into_iter()
            .map(|p| PlayerSeatView {
                actor_id: p.id,
                seat_no: p.seat_no,
                display_name: p.display_name,
            })
            .collect();
        let mut b = Board::new(input.room_id, seats, rng);
        let invalid = || AbiError::new("invalid_config", "玩法或棋子分配无效");
        let mode = match input.config.get("mode").map_or(Some(0), Value::as_u64) {
            Some(0) => state::Mode::Classic,
            Some(1) => state::Mode::Short,
            Some(n @ (8 | 16 | 32)) => state::Mode::Timed(n as u32),
            _ => return Err(invalid()),
        };
        if let Some(flag) = input.config.get("allow_off_turn_banking") {
            b.allow_off_turn_banking = flag.as_bool().ok_or_else(|| {
                AbiError::new("invalid_config", "回合外银行业务仅可设为开启或关闭")
            })?;
        }
        // 无等候房的模拟对局按座号分配，不消耗决定先手或地契的随机流。
        let rows = input
            .config
            .get("__atp_seats")
            .map(|data| {
                data.as_array()
                    .filter(|v| v.len() == b.people.len())
                    .ok_or_else(invalid)
            })
            .transpose()?;
        let mut taken = BTreeSet::new();
        for (index, player) in b.people.iter_mut().enumerate() {
            let token = if let Some(rows) = rows {
                let key = rows[index]["pawn"].as_str().ok_or_else(invalid)?;
                (0..catalog::TOKENS.len())
                    .find(|n| key == format!("pawn_{n}"))
                    .ok_or_else(invalid)?
            } else {
                index
            };
            if !taken.insert(token) {
                return Err(invalid());
            }
            player.token = Some(token);
        }
        let mut events = vec![NewEvent {
            event_type: "game_created".into(),
            actor_id: None,
            payload: json!({"summary":b.summary}),
            visibility: VisibilityScope::Public,
        }];
        b.start_game(mode, rng, &mut events);
        let identities = b
            .people
            .iter()
            .map(|p| {
                (
                    p.seat.actor_id.clone(),
                    PlayerIdentity {
                        role_id: None,
                        team_id: None,
                    },
                )
            })
            .collect();
        Ok(InitGameOutput {
            state: PluginState {
                phase: b.phase(),
                data: encode(&b)?,
                identities,
            },
            events,
        })
    }
    fn validate_action(&self, i: ValidateActionInput) -> Result<ValidationResult, AbiError> {
        Ok(match board(&i.state)?.check(&i.actor_id, &i.action) {
            Ok(()) => ValidationResult::Valid,
            Err(msg) => ValidationResult::Invalid {
                code: "illegal_action".into(),
                message: msg.into(),
                hint: Some("请按当前交易或建造选项核对地块编号、金额上下限与抵押状态。".into()),
            },
        })
    }
    fn apply_action(
        &self,
        i: ApplyActionInput,
        rng: &mut impl PluginRng,
    ) -> Result<ApplyActionOutput, AbiError> {
        let mut state = i.state;
        let mut b = board(&state.data)?;
        let events = b.apply(&i.actor_id, &i.action, rng)?;
        let phase = b.phase();
        // 同一阶段内可有连续掷骰、竞价或编辑报价，每个决定都消耗旧操作序号。
        let reenter_phase =
            state.phase.name == phase.name && state.phase.round_num == phase.round_num;
        state.phase = phase;
        state.data = encode(&b)?;
        Ok(ApplyActionOutput {
            state,
            events,
            reenter_phase,
        })
    }
    fn get_fallback_action(&self, i: FallbackActionInput) -> Result<Option<GameAction>, AbiError> {
        let b = board(&i.state.data)?;
        Ok(b.actor()
            .filter(|&p| b.people[p].seat.actor_id == i.actor_id)
            .and_then(|_| b.fallback_action()))
    }
    fn check_victory(&self, i: CheckVictoryInput) -> Result<Option<VictoryResult>, AbiError> {
        Ok(board(&i.state)?.outcome)
    }
    fn query_agent_context(
        &self,
        input: QueryAgentContextInput,
    ) -> Result<Option<AgentQueryResult>, AbiError> {
        if input.viewer.access != ViewerAccess::Player {
            return Ok(None);
        }
        let game = board(&input.state.data)?;
        Ok(game.report(&input.viewer, input.query))
    }

    fn project_view(&self, i: ProjectViewInput) -> Result<ProjectedView, AbiError> {
        Ok(board(&i.state.data)?.view(i.viewer))
    }
    fn project_presentation(
        &self,
        i: ProjectPresentationInput,
    ) -> Result<Option<Presentation>, AbiError> {
        Ok(view::presentation(&i.step_events))
    }
}
export_plugin!(Monopoly);
