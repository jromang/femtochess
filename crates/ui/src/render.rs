//! Draws a `View` on the device's window. Presentation only: no game logic here.

use std::fmt::Write as _;
use std::rc::Rc;

use femtochess_ui_model::{
    BoardView, ClockTile, CorrectionLine, HeardMark, Light, Mark, MenuIcon, Qr, RowSide, StatusBar,
    Tone, View, VintageItem, VintageRow, VintageScreen,
};
use slint::{ModelRc, SharedString, VecModel};

use crate::{
    AnalysisLineData, ChoiceData, ClockRowData, ClockTileData, DeviceWindow, FixLine,
    HeardLineData, HomeTileData, LichessRowData, MenuRowData, RatedGameData, RowData, SquareData,
    StatusData, TileData, UpdateRowData, VintageItemData, VoiceChoiceData,
};

#[expect(clippy::too_many_lines, reason = "to be split by #289")]
pub(crate) fn show(d: &DeviceWindow, view: &View) {
    match view {
        View::Home(v) => {
            d.set_screen(25);
            d.set_home_bar(status(&v.bar));
            d.set_hm_play(v.play.as_str().into());
            d.set_hm_opponent(v.opponent.as_str().into());
            d.set_hm_set_up(v.set_up.as_str().into());
            d.set_hm_can_set_up(v.can_set_up);
            d.set_hm_notice(v.notice.as_str().into());
            let tiles: Vec<HomeTileData> = v
                .tiles
                .iter()
                .map(|t| HomeTileData {
                    label: t.label.as_str().into(),
                    detail: t.detail.as_str().into(),
                    enabled: t.enabled,
                })
                .collect();
            d.set_hm_tiles(ModelRc::from(Rc::new(VecModel::from(tiles))));
        }
        View::Games(v) => {
            d.set_screen(28);
            d.set_gm_title(v.title.as_str().into());
            d.set_gm_tabs(choices(&v.tabs));
            d.set_gm_items(vintage_items(&v.items));
            d.set_gm_key(v.key.as_str().into());
        }
        View::Replay(v) => {
            d.set_screen(29);
            d.set_rp_tone(match v.tone {
                Tone::Step => 0,
                Tone::Play => 1,
                Tone::Fix => 2,
                Tone::Good => 3,
            });
            d.set_rp_title(v.title.as_str().into());
            d.set_rp_status(v.status.as_str().into());
            d.set_rp_caption(v.caption.as_str().into());
            d.set_rp_headline(v.headline.as_str().into());
            d.set_rp_mark(v.mark.as_str().into());
            d.set_rp_from_to(v.from_to.as_str().into());
            d.set_rp_about(v.about.as_str().into());
            d.set_rp_text(v.text.as_str().into());
            d.set_rp_fixes(fixes(&v.fixes));
            let (back, forward) = v.steps.unwrap_or_default();
            d.set_rp_steps(v.steps.is_some());
            d.set_rp_can_back(back);
            d.set_rp_can_forward(forward);
            let actions: Vec<SharedString> =
                v.actions.iter().map(|x| x.label.as_str().into()).collect();
            d.set_rp_actions(ModelRc::from(Rc::new(VecModel::from(actions))));
            d.set_rp_main(v.main.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1));
            d.set_rp_note(v.note.as_str().into());
            set_board(d, &v.board);
        }
        View::Training(v) => {
            d.set_screen(30);
            d.set_tr_title(v.title.as_str().into());
            d.set_tr_status(v.status.as_str().into());
            d.set_tr_subject_label(v.subject_label.as_str().into());
            d.set_tr_subject(v.subject.as_str().into());
            let [first, second] = &v.choices;
            d.set_tr_first_label(first.label.as_str().into());
            d.set_tr_first(choices(&first.options));
            d.set_tr_second_label(second.label.as_str().into());
            d.set_tr_second(choices(&second.options));
            d.set_tr_start(v.start.as_str().into());
            d.set_tr_note(v.note.as_str().into());
        }
        View::SetUp(v) => {
            d.set_screen(0);
            d.set_setup_title(v.title.as_str().into());
            d.set_setup_hint(v.hint.as_str().into());
            d.set_setup_button(v.button.as_str().into());
        }
        View::Rest(v) => {
            d.set_screen(22);
            d.set_rs_bar(status(&v.bar));
            d.set_rs_time(v.time.as_str().into());
            d.set_rs_suffix(v.suffix.as_str().into());
            d.set_rs_date(v.date.as_str().into());
            d.set_rs_known(v.known);
            d.set_rs_status(v.status.as_str().into());
            d.set_rs_hint(v.hint.as_str().into());
            d.set_rs_button(v.set_by_hand.as_deref().unwrap_or_default().into());
        }
        View::TimeZones(v) => {
            d.set_screen(23);
            d.set_tz_title(v.title.as_str().into());
            d.set_tz_tabs(choices(&v.tabs));
            d.set_tz_items(vintage_items(&v.items));
            d.set_tz_chosen(v.chosen.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1));
            let tab = v.tabs.iter().find(|t| t.selected).map(|t| t.label.as_str());
            d.set_tz_key(tab.unwrap_or_default().into());
        }
        View::SetTime(v) => {
            d.set_screen(24);
            d.set_sh_title(v.title.as_str().into());
            d.set_sh_time(v.time.as_str().into());
            d.set_sh_date(v.date.as_str().into());
            d.set_sh_fields(choices(&v.fields));
            d.set_sh_value(v.value.as_str().into());
            d.set_sh_unit("".into());
            d.set_sh_save(v.save.as_str().into());
        }
        View::Lichess(v) => {
            d.set_screen(7);
            d.set_lc_title(v.title.as_str().into());
            d.set_lc_status(v.status.as_str().into());
            d.set_lc_headline(v.headline.as_str().into());
            d.set_lc_text(v.text.as_str().into());
            d.set_lc_address(v.address.as_str().into());
            d.set_lc_action(v.action.as_deref().unwrap_or("").into());
            d.set_lc_has_qr(v.qr.is_some());
            if let Some(qr) = &v.qr {
                d.set_lc_qr(qr_image(qr, 208));
            }
        }
        View::NewGame(n) => {
            d.set_screen(4);
            d.set_ng_online(n.online.as_str().into());
            d.set_ng_title(n.title.as_str().into());
            d.set_ng_opponents(choices(&n.opponents));
            d.set_ng_elo(n.elo.as_str().into());
            d.set_ng_elo_unit(n.elo_unit.as_str().into());
            d.set_ng_player(n.player.as_str().into());
            d.set_ng_elo_fraction(n.elo_fraction);
            d.set_ng_program(n.program.as_str().into());
            d.set_ng_program_detail(n.program_detail.as_str().into());
            d.set_ng_vintage(n.machine.is_some());
            if let Some(machine) = &n.machine {
                d.set_ng_machine(vintage_row(machine));
            }
            d.set_ng_program_level(n.program_level.as_str().into());
            d.set_ng_program_pace(n.program_pace.as_str().into());
            d.set_ng_program_module(n.program_module.as_str().into());
            d.set_ng_program_note(n.program_note.as_str().into());
            d.set_ng_program_missing(n.program_missing);
            d.set_ng_can_start(n.can_start);
            d.set_ng_colors(choices(&n.colors));
            d.set_ng_clock_label(n.clock_label.as_str().into());
            d.set_ng_time(n.time_control.as_str().into());
            d.set_ng_start(n.start.as_str().into());
        }
        View::Vintage(v) => match v.screen {
            VintageScreen::Tabs => {
                d.set_screen(18);
                d.set_vp_title(v.title.as_str().into());
                d.set_vp_status(v.status.as_str().into());
                d.set_vp_tabs(choices(&v.tabs));
                d.set_vp_near(v.near.as_str().into());
                d.set_vp_elo(v.elo.as_str().into());
                d.set_vp_elo_unit(v.elo_unit.as_str().into());
                d.set_vp_items(vintage_items(&v.items));
                let tab = v.tabs.iter().find(|t| t.selected).map(|t| t.label.as_str());
                d.set_vp_list(format!("{} {}", tab.unwrap_or_default(), v.elo).into());
            }
            VintageScreen::Maker => {
                d.set_screen(19);
                d.set_vm_title(v.title.as_str().into());
                d.set_vm_status(v.status.as_str().into());
                d.set_vm_items(vintage_items(&v.items));
            }
            VintageScreen::Versions => {
                d.set_screen(20);
                d.set_vv_title(v.title.as_str().into());
                d.set_vv_items(vintage_items(&v.items));
            }
        },
        View::PhoneApp(v) => {
            d.set_screen(6);
            d.set_ph_title(v.title.as_str().into());
            d.set_ph_status(v.status.as_str().into());
            d.set_ph_asks(v.asks.as_str().into());
            d.set_ph_from(v.from.as_str().into());
            d.set_ph_to(v.to.as_str().into());
            d.set_ph_hint(v.hint.as_str().into());
            set_board(d, &v.board);
        }
        View::Setup(v) => {
            d.set_screen(5);
            d.set_su_title(v.title.as_str().into());
            d.set_su_turn_label(v.turn_label.as_str().into());
            d.set_su_turns(choices(&v.turns));
            d.set_su_castling_label(v.castling_label.as_str().into());
            d.set_su_castle_white(choices(&v.castling[..2]));
            d.set_su_castle_black(choices(&v.castling[2..]));
            d.set_su_flip(v.flip.as_str().into());
            d.set_su_start(v.start.as_str().into());
            d.set_su_message(v.message.as_str().into());
            d.set_su_error(v.error);
            set_board(d, &v.board);
        }
        View::Game(g) => {
            d.set_screen(1);
            d.set_opp_name(g.opponent.name.as_str().into());
            d.set_opp_clock(g.opponent.clock.as_str().into());
            d.set_opp_running(g.opponent.running);
            d.set_you_name(g.you.name.as_str().into());
            d.set_you_detail(g.you.detail.as_str().into());
            d.set_you_clock(g.you.clock.as_str().into());
            d.set_you_running(g.you.running);
            d.set_caption(g.caption.as_str().into());
            d.set_headline(g.headline.as_str().into());
            d.set_detail(g.detail.as_str().into());
            d.set_game_over(g.game_over);
            d.set_opp_detail(g.opponent.detail.as_str().into());
            let labels: Vec<SharedString> =
                g.actions.iter().map(|a| a.label.as_str().into()).collect();
            d.set_actions(ModelRc::from(Rc::new(VecModel::from(labels))));
            d.set_hurry(g.hurry);
            let menu: Vec<MenuRowData> = g
                .menu
                .iter()
                .map(|row| MenuRowData {
                    icon: match row.icon {
                        MenuIcon::Switch => 0,
                        MenuIcon::SetUp => 1,
                        MenuIcon::Guest => 2,
                    },
                    label: row.label.as_str().into(),
                    detail: row.detail.as_str().into(),
                    on: row.on.map_or(-1, i32::from),
                })
                .collect();
            d.set_menu(ModelRc::from(Rc::new(VecModel::from(menu))));
            let told = g.rating.as_ref();
            d.set_you_rating(told.map_or("", |t| t.text.as_str()).into());
            d.set_you_counted(told.is_some_and(|t| t.counted));
            d.set_you_asks(told.is_some_and(|t| t.open));
            let who = g.who.as_ref();
            d.set_who_title(who.map_or("", |w| w.title.as_str()).into());
            if let Some(who) = who {
                d.set_who_detail(who.detail.as_str().into());
                d.set_who_me(who.me.as_str().into());
                d.set_who_guest(who.guest.as_str().into());
            }
        }
        View::Voice(v) => {
            d.set_screen(32);
            d.set_vo_title(v.title.as_str().into());
            let (part, place, done) = match &v.progress {
                Some((part, place, done)) => (part.as_str(), place.as_str(), *done),
                None => ("", "", 0.0),
            };
            d.set_vo_part(part.into());
            d.set_vo_place(place.into());
            d.set_vo_done(done);
            d.set_vo_line(v.line.as_str().into());
            d.set_vo_said(v.said.as_str().into());
            d.set_vo_talk(v.talk.as_str().into());
            d.set_vo_level(v.level.unwrap_or(-1.0));
            d.set_vo_headline(v.headline.as_str().into());
            d.set_vo_text(v.text.as_str().into());
            d.set_vo_note(v.note.as_str().into());
            d.set_vo_problem(v.problem);
            let rows: Vec<VoiceChoiceData> = v
                .choices
                .iter()
                .map(|(label, options)| VoiceChoiceData {
                    label: label.as_str().into(),
                    options: choices(options),
                })
                .collect();
            d.set_vo_choices(ModelRc::from(Rc::new(VecModel::from(rows))));
            let (switch, on) = v.switch.as_ref().map_or(("", false), |(s, on)| (s, *on));
            d.set_vo_switch(switch.into());
            d.set_vo_switch_on(on);
            let strings = |list: &[String]| {
                let list: Vec<SharedString> = list.iter().map(|s| s.as_str().into()).collect();
                ModelRc::from(Rc::new(VecModel::from(list)))
            };
            let heard: Vec<HeardLineData> = v
                .heard
                .iter()
                .map(|line| HeardLineData {
                    text: line.text.as_str().into(),
                    mark: match line.mark {
                        HeardMark::None => 0,
                        HeardMark::Heard => 1,
                        HeardMark::Now => 2,
                        HeardMark::Bad => 3,
                    },
                    why: line.why.as_str().into(),
                })
                .collect();
            d.set_vo_heard(ModelRc::from(Rc::new(VecModel::from(heard))));
            d.set_vo_heard_at(v.heard_at as i32);
            d.set_vo_recordings(strings(&v.recordings));
            d.set_vo_listen(v.listen.as_str().into());
            let (file, detail) = v.file.as_ref().map_or(("", ""), |(f, d)| (f, d));
            d.set_vo_file(file.into());
            d.set_vo_file_detail(detail.into());
            d.set_vo_has_qr(v.qr.is_some());
            if let Some(qr) = &v.qr {
                d.set_vo_qr(qr_image(qr, 164));
            }
            d.set_vo_main(v.main.as_str().into());
            d.set_vo_bar(strings(&v.bar));
        }
        View::Rating(v) => {
            d.set_screen(31);
            d.set_rt_title(v.title.as_str().into());
            d.set_rt_start_over(v.start_over.as_str().into());
            d.set_rt_headline(v.headline.as_str().into());
            d.set_rt_detail(v.detail.as_str().into());
            let [source, maia] = &v.choices;
            d.set_rt_source_label(source.label.as_str().into());
            d.set_rt_source(choices(&source.options));
            d.set_rt_maia_label(maia.label.as_str().into());
            d.set_rt_maia(choices(&maia.options));
            d.set_rt_by_hand(v.by_hand);
            let games: Vec<RatedGameData> = v
                .games
                .iter()
                .map(|(opponent, result, points)| RatedGameData {
                    opponent: opponent.as_str().into(),
                    result: result.as_str().into(),
                    points: points.as_str().into(),
                })
                .collect();
            d.set_rt_games(ModelRc::from(Rc::new(VecModel::from(games))));
        }
        View::Lobby(v) => {
            d.set_screen(8);
            d.set_lb_title(v.title.as_str().into());
            d.set_lb_user(v.user.as_str().into());
            let (top, bottom) = v.times.split_at(v.times.len().min(3));
            d.set_lb_times_top(tiles(top));
            d.set_lb_times_bottom(tiles(bottom));
            d.set_lb_ai(tile(&v.ai));
            d.set_lb_modes(choices(&v.modes));
            d.set_lb_note(v.note.as_str().into());
            d.set_lb_problem(v.problem);
        }
        View::Ai(v) => {
            d.set_screen(9);
            d.set_ai_title(v.title.as_str().into());
            let (top, bottom) = v.levels.split_at(v.levels.len().min(4));
            d.set_ai_levels_top(choices(top));
            d.set_ai_levels_bottom(choices(bottom));
            d.set_ai_colors(choices(&v.colors));
            d.set_ai_clock_label(v.clock_label.as_str().into());
            d.set_ai_time(v.time.as_str().into());
            d.set_ai_start(v.start.as_str().into());
        }
        View::Clock(v) => {
            d.set_screen(14);
            d.set_ck_title(v.title.as_str().into());
            d.set_ck_modes(choices(&v.modes));
            d.set_ck_columns(v.columns as i32);
            d.set_ck_rows(tile_rows(&v.tiles, v.columns));
            d.set_ck_custom(choice(&v.custom));
        }
        View::Custom(v) => {
            d.set_screen(24);
            d.set_sh_title(v.title.as_str().into());
            d.set_sh_time(v.headline.as_str().into());
            d.set_sh_date(v.words.as_str().into());
            d.set_sh_fields(choices(&v.choices));
            d.set_sh_value(v.value.as_str().into());
            d.set_sh_unit(v.unit.as_str().into());
            d.set_sh_save(v.save.as_str().into());
        }
        View::Books(v) => {
            d.set_screen(15);
            d.set_bk_title(v.title.as_str().into());
            d.set_bk_pages(choices(&v.pages));
            d.set_bk_columns(v.columns as i32);
            d.set_bk_rows(tile_rows(&v.tiles, v.columns));
        }
        View::Wifi(v) => {
            d.set_screen(16);
            d.set_wf_title(v.title.as_str().into());
            d.set_wf_headline(v.headline.as_str().into());
            d.set_wf_text(v.text.as_str().into());
            d.set_wf_detail(v.detail.as_str().into());
            d.set_wf_problem(v.problem);
            d.set_wf_has_qr(v.qr.is_some());
            if let Some(qr) = &v.qr {
                d.set_wf_qr(qr_image(qr, 208));
            }
            let labels: Vec<SharedString> =
                v.actions.iter().map(|a| a.label.as_str().into()).collect();
            d.set_wf_actions(ModelRc::from(Rc::new(VecModel::from(labels))));
        }
        View::Settings(v) => {
            d.set_screen(12);
            d.set_st_title(v.title.as_str().into());
            let rows: Vec<RowData> = v
                .rows
                .iter()
                .map(|r| RowData {
                    label: r.label.as_str().into(),
                    value: r.value.as_str().into(),
                    hint: r.hint.as_str().into(),
                    enabled: r.enabled,
                })
                .collect();
            d.set_st_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
        }
        View::Updates(v) => {
            d.set_screen(27);
            d.set_up_title(v.title.as_str().into());
            d.set_up_headline(v.headline.as_str().into());
            d.set_up_text(v.text.as_str().into());
            d.set_up_problem(v.problem);
            d.set_up_progress(v.progress.unwrap_or(-1.0));
            let rows: Vec<UpdateRowData> = v
                .rows
                .iter()
                .map(|r| UpdateRowData {
                    label: r.label.as_str().into(),
                    value: r.value.as_str().into(),
                    tick: match r.ticked {
                        None => 0,
                        Some(false) => 1,
                        Some(true) => 2,
                    },
                })
                .collect();
            d.set_up_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
            let labels: Vec<SharedString> =
                v.actions.iter().map(|a| a.label.as_str().into()).collect();
            d.set_up_actions(ModelRc::from(Rc::new(VecModel::from(labels))));
        }
        View::Sound(v) => {
            d.set_screen(13);
            d.set_sv_title(v.title.as_str().into());
            d.set_sv_sounds_label(v.sounds_label.as_str().into());
            d.set_sv_sounds(choices(&v.sounds));
            d.set_sv_speak_label(v.speak_label.as_str().into());
            d.set_sv_speak(choices(&v.speak));
            d.set_sv_try(v.try_voice.as_deref().unwrap_or("").into());
        }
        View::Challenge(v) => {
            d.set_screen(11);
            d.set_ch_title(v.title.as_str().into());
            d.set_ch_name(v.name.as_str().into());
            d.set_ch_rating(v.rating.as_str().into());
            d.set_ch_detail(v.detail.as_str().into());
            d.set_ch_color(v.color.as_str().into());
            d.set_ch_accept(v.accept.as_str().into());
            d.set_ch_decline(v.decline.as_str().into());
        }
        View::Seeking(v) => {
            d.set_screen(10);
            d.set_sk_title(v.title.as_str().into());
            d.set_sk_headline(v.headline.as_str().into());
            d.set_sk_detail(v.detail.as_str().into());
            d.set_sk_cancel(v.cancel.as_deref().unwrap_or("").into());
        }
        View::EngineMove(e) => {
            d.set_screen(2);
            d.set_em_title(e.title.as_str().into());
            d.set_em_status(e.status.as_str().into());
            d.set_em_san(e.san.as_str().into());
            d.set_em_from_to(e.from_to.as_str().into());
            d.set_em_spoken(e.spoken.as_str().into());
            d.set_em_news(e.news.as_str().into());
            let undo = e.undo.as_ref().map_or("", |a| a.label.as_str());
            d.set_em_undo(undo.into());
            set_board(d, &e.board);
        }
        View::Analysis(a) => {
            d.set_screen(17);
            d.set_an_eval(a.eval.as_str().into());
            d.set_an_engine(a.engine.as_str().into());
            d.set_an_to_move(a.to_move.as_str().into());
            d.set_an_white_share(a.white_share);
            let lines: Vec<AnalysisLineData> = a
                .lines
                .iter()
                .map(|l| AnalysisLineData {
                    score: l.score.as_str().into(),
                    moves: l.moves.as_str().into(),
                })
                .collect();
            d.set_an_lines(ModelRc::from(Rc::new(VecModel::from(lines))));
            let (title, rows) = match &a.lichess {
                Some(section) => (
                    section.title.as_str(),
                    section
                        .rows
                        .iter()
                        .map(|r| LichessRowData {
                            label: r.label.as_str().into(),
                            text: r.text.as_str().into(),
                            share: r.share.unwrap_or(-1.0),
                        })
                        .collect(),
                ),
                None => ("", Vec::new()),
            };
            d.set_an_lichess_title(title.into());
            d.set_an_lichess_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
            let actions: Vec<SharedString> =
                a.actions.iter().map(|x| x.label.as_str().into()).collect();
            d.set_an_actions(ModelRc::from(Rc::new(VecModel::from(actions))));
        }
        View::Tutor(v) => {
            d.set_screen(26);
            d.set_tu_mark(v.mark.as_str().into());
            d.set_tu_name(v.name.as_str().into());
            d.set_tu_eval(v.eval.as_str().into());
            d.set_tu_san(v.san.as_str().into());
            d.set_tu_reason(v.reason.as_str().into());
            d.set_tu_line(v.line.as_str().into());
            d.set_tu_threat(v.threat);
            d.set_tu_players(v.players.as_str().into());
            let actions: Vec<SharedString> =
                v.actions.iter().map(|x| x.label.as_str().into()).collect();
            d.set_tu_actions(ModelRc::from(Rc::new(VecModel::from(actions))));
            set_board(d, &v.board);
        }
        View::Interrupted(v) => {
            d.set_screen(21);
            d.set_it_title(v.title.as_str().into());
            d.set_it_detail(v.detail.as_str().into());
            d.set_it_hint(v.hint.as_str().into());
            let actions: Vec<SharedString> =
                v.actions.iter().map(|x| x.label.as_str().into()).collect();
            d.set_it_actions(ModelRc::from(Rc::new(VecModel::from(actions))));
            set_board(d, &v.board);
        }
        View::FixBoard(f) => {
            d.set_screen(3);
            d.set_fix_title(f.title.as_str().into());
            d.set_fix_status(f.status.as_str().into());
            d.set_fix_hint(f.hint.as_str().into());
            d.set_fixes(fixes(&f.corrections));
            set_board(d, &f.board);
        }
    }
}

/// The first corrections, as many as fit beside the board.
fn fixes(corrections: &[CorrectionLine]) -> ModelRc<FixLine> {
    let lines: Vec<FixLine> = corrections
        .iter()
        .take(3)
        .map(|c| FixLine {
            verb: c.verb.as_str().into(),
            target: c.target.as_str().into(),
        })
        .collect();
    ModelRc::from(Rc::new(VecModel::from(lines)))
}

/// A top bar: its texts, and each icon 0 hidden, 1 off, 2 on.
fn status(bar: &StatusBar) -> StatusData {
    let light = |l: Light| match l {
        Light::Hidden => 0,
        Light::Off => 1,
        Light::On => 2,
    };
    StatusData {
        title: bar.title.as_str().into(),
        time: bar.time.as_str().into(),
        date: bar.date.as_str().into(),
        board: light(bar.board),
        wifi: light(bar.wifi),
        bluetooth: light(bar.bluetooth),
    }
}

fn tile(t: &femtochess_ui_model::Tile) -> TileData {
    TileData {
        label: t.label.as_str().into(),
        sub: t.sub.as_str().into(),
    }
}

fn tiles(list: &[femtochess_ui_model::Tile]) -> ModelRc<TileData> {
    let data: Vec<TileData> = list.iter().map(tile).collect();
    ModelRc::from(Rc::new(VecModel::from(data)))
}

/// A machine of the vintage picker, or New game's card.
fn vintage_row(row: &VintageRow) -> VintageItemData {
    let (side, count) = match row.side {
        RowSide::None => (0, 0),
        RowSide::Star { on: false, .. } => (1, 0),
        RowSide::Star { on: true, .. } => (2, 0),
        RowSide::Chosen => (3, 0),
        RowSide::Versions(n) => (4, n),
        RowSide::More => (5, 0),
    };
    VintageItemData {
        kind: 0,
        name: row.name.as_str().into(),
        detail: row.detail.as_str().into(),
        elo: row.elo.as_str().into(),
        side,
        count: if count > 0 {
            count.to_string().into()
        } else {
            SharedString::new()
        },
        selected: row.selected,
        missing: row.missing,
    }
}

/// The picker's list: its machines, headings and paragraphs.
fn vintage_items(items: &[VintageItem]) -> ModelRc<VintageItemData> {
    let text = |kind, text: &str| VintageItemData {
        kind,
        name: text.into(),
        ..VintageItemData::default()
    };
    let data: Vec<VintageItemData> = items
        .iter()
        .map(|item| match item {
            VintageItem::Row(row) => vintage_row(row),
            VintageItem::Heading(heading) => text(1, heading),
            VintageItem::Note(note) => text(2, note),
        })
        .collect();
    ModelRc::from(Rc::new(VecModel::from(data)))
}

fn choice(c: &femtochess_ui_model::Choice) -> ChoiceData {
    ChoiceData {
        label: c.label.as_str().into(),
        selected: c.selected,
        enabled: c.enabled,
    }
}

fn choices(list: &[femtochess_ui_model::Choice]) -> ModelRc<ChoiceData> {
    let data: Vec<ChoiceData> = list.iter().map(choice).collect();
    ModelRc::from(Rc::new(VecModel::from(data)))
}

fn set_board(d: &DeviceWindow, board: &BoardView) {
    let squares: Vec<SquareData> = board
        .squares
        .iter()
        .map(|s| SquareData {
            col: i32::from(s.col),
            row: i32::from(s.row),
            dark: s.dark,
            solid: s
                .piece
                .map(|p| SharedString::from(p.solid.to_string()))
                .unwrap_or_default(),
            outline: s
                .piece
                .and_then(|p| p.outline)
                .map(|c| SharedString::from(c.to_string()))
                .unwrap_or_default(),
            white: s.piece.is_some_and(|p| p.white),
            ghost: s.piece.is_some_and(|p| p.ghost),
            mark: match s.mark {
                Mark::None => 0,
                Mark::Last => 1,
                Mark::Target => 2,
                Mark::Wrong => 3,
            },
        })
        .collect();
    d.set_board(ModelRc::from(Rc::new(VecModel::from(squares))));
    d.set_has_arrow(board.arrow.is_some());
    d.set_arrow(board.arrow.map(arrow_path).unwrap_or_default().into());
}

/// A filled arrow from one square centre to another, as SVG path commands in square units.
fn arrow_path(((x1, y1), (x2, y2)): ((f32, f32), (f32, f32))) -> String {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = dx.hypot(dy).max(f32::EPSILON);
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    let (shaft, head_half, head_len) = (0.12, 0.30, 0.42);
    let (sx, sy) = (x1 + ux * 0.2, y1 + uy * 0.2);
    let (ex, ey) = (x2 - ux * 0.12, y2 - uy * 0.12);
    let (bx, by) = (ex - ux * head_len, ey - uy * head_len);
    let points = [
        (sx + nx * shaft, sy + ny * shaft),
        (bx + nx * shaft, by + ny * shaft),
        (bx + nx * head_half, by + ny * head_half),
        (ex, ey),
        (bx - nx * head_half, by - ny * head_half),
        (bx - nx * shaft, by - ny * shaft),
        (sx - nx * shaft, sy - ny * shaft),
    ];
    let mut path = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        let _ = write!(path, "{} {x:.3} {y:.3} ", if i == 0 { "M" } else { "L" });
    }
    path.push('Z');
    path
}

/// A QR code as black modules on white, with the quiet zone around it, at the largest whole
/// number of pixels per module that fits `target` pixels.
fn qr_image(qr: &Qr, target: usize) -> slint::Image {
    const QUIET: usize = 4;
    let modules = qr.size + 2 * QUIET;
    let scale = (target / modules).max(1);
    let side = modules * scale;
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(side as u32, side as u32);
    for (i, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i % side / scale, i / side / scale);
        let inside = (QUIET..QUIET + qr.size).contains(&x) && (QUIET..QUIET + qr.size).contains(&y);
        let dark = inside && qr.dark[(y - QUIET) * qr.size + (x - QUIET)];
        let v = if dark { 0 } else { 255 };
        *pixel = slint::Rgb8Pixel { r: v, g: v, b: v };
    }
    slint::Image::from_rgb8(buffer)
}

/// Tiles in rows of `columns`.
fn tile_rows(tiles: &[ClockTile], columns: usize) -> ModelRc<ClockRowData> {
    let rows: Vec<ClockRowData> = tiles
        .chunks(columns.max(1))
        .map(|row| {
            let tiles: Vec<ClockTileData> = row
                .iter()
                .map(|t| ClockTileData {
                    label: t.label.as_str().into(),
                    sub: t.sub.as_str().into(),
                    selected: t.selected,
                })
                .collect();
            ClockRowData {
                tiles: ModelRc::from(Rc::new(VecModel::from(tiles))),
            }
        })
        .collect();
    ModelRc::from(Rc::new(VecModel::from(rows)))
}
