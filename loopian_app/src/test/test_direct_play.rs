#![cfg(test)]
use crate::cmd::direct_play::DirectPlay;
use crate::common::lpnlib::*;
use nannou::prelude::KeyCode;

#[test]
fn note_on_off() {
    let mut dp = DirectPlay::new();
    // A=d, K=+d, U=li
    assert_eq!(
        dp.note_key_pressed(&KeyCode::KeyA, RIGHT1, 60),
        Some(MsgDirect::NoteOn(RIGHT1 as i16, 60))
    );
    assert_eq!(
        dp.note_key_pressed(&KeyCode::KeyK, RIGHT1, 60),
        Some(MsgDirect::NoteOn(RIGHT1 as i16, 72))
    );
    assert_eq!(
        dp.note_key_pressed(&KeyCode::KeyU, LEFT1, 36),
        Some(MsgDirect::NoteOn(LEFT1 as i16, 46))
    );
    // 鳴らしているキーをもう一度押しても何もしない
    assert_eq!(dp.note_key_pressed(&KeyCode::KeyA, RIGHT1, 60), None);
    // 音のキーでなければ何もしない
    assert_eq!(dp.note_key_pressed(&KeyCode::KeyV, RIGHT1, 60), None);
    // 離すと、押したときの値で止める
    assert_eq!(
        dp.note_key_released(&KeyCode::KeyA),
        Some(MsgDirect::NoteOff(RIGHT1 as i16, 60))
    );
    assert_eq!(dp.note_key_released(&KeyCode::KeyA), None);
    // モードから出たら残りをすべて止める
    dp.enter();
    assert_eq!(dp.exit(), Some(MsgDirect::AllOff));
    assert!(!dp.is_active());
    assert_eq!(dp.note_key_released(&KeyCode::KeyK), None);
    assert_eq!(dp.exit(), None);
}

#[test]
fn octave_shift() {
    let mut dp = DirectPlay::new();
    dp.oct_key(&KeyCode::KeyQ, true);
    assert_eq!(
        dp.note_key_pressed(&KeyCode::KeyS, RIGHT1, 60),
        Some(MsgDirect::NoteOn(RIGHT1 as i16, 50))
    );
    // Q を離しても、鳴っている音は押したときの値で止める
    dp.oct_key(&KeyCode::KeyQ, false);
    assert_eq!(
        dp.note_key_released(&KeyCode::KeyS),
        Some(MsgDirect::NoteOff(RIGHT1 as i16, 50))
    );
    dp.oct_key(&KeyCode::KeyI, true);
    assert_eq!(
        dp.note_key_pressed(&KeyCode::KeyS, RIGHT1, 60),
        Some(MsgDirect::NoteOn(RIGHT1 as i16, 74))
    );
    // Q と I を両方押しているときは、ずらさない
    dp.oct_key(&KeyCode::KeyQ, true);
    assert_eq!(
        dp.note_key_pressed(&KeyCode::KeyD, RIGHT1, 60),
        Some(MsgDirect::NoteOn(RIGHT1 as i16, 64))
    );
    // アクティブでなくなったら、Q・I も離したことにする
    assert_eq!(dp.focus_lost(), MsgDirect::AllOff);
    assert_eq!(
        dp.note_key_pressed(&KeyCode::KeyD, RIGHT1, 60),
        Some(MsgDirect::NoteOn(RIGHT1 as i16, 64))
    );
}

#[test]
fn base_note_follows_oct() {
    let (txmsg, _rxmsg) = std::sync::mpsc::channel();
    let mut cmd = crate::cmd::cmdparse::LoopianCmd::new(txmsg);
    assert_eq!(cmd.get_input_base_note(), 60);
    cmd.put_and_get_responce("set.oct(+1)");
    assert_eq!(cmd.get_input_base_note(), 72);
    cmd.put_and_get_responce("left1");
    assert_eq!(cmd.get_input_base_note(), 36);
}

/// キー入力から、直接演奏モードの出入りと発音までを通して確かめる
#[test]
fn direct_mode_via_key_input() {
    use crate::cmd::input_txt::{InputText, KeyInput};
    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut itxt = InputText::new(txmsg);
    let mut gmsg = Vec::new();
    fn type_key(itxt: &mut InputText, key: KeyCode, ch: &str) {
        let mut gmsg = Vec::new();
        itxt.key_input(KeyInput::Pressed(key, Some(ch.to_string()), false), &mut gmsg);
        itxt.key_input(KeyInput::Released(key), &mut gmsg);
    }
    for (k, c) in [(KeyCode::KeyD, "d"), (KeyCode::KeyP, "p")] {
        type_key(&mut itxt, k, c);
    }
    type_key(&mut itxt, KeyCode::Enter, "\r");
    assert!(itxt.is_direct_mode());
    let direct_msgs = |rx: &std::sync::mpsc::Receiver<ElpsMsg>| -> Vec<MsgDirect> {
        rx.try_iter()
            .filter_map(|m| match m {
                ElpsMsg::Direct(d) => Some(d),
                _ => None,
            })
            .collect()
    };
    let _ = direct_msgs(&rxmsg);

    // モードの中では鳴り、文字は入らない。キーリピートは無視する
    itxt.key_input(KeyInput::Pressed(KeyCode::KeyA, Some("a".into()), false), &mut gmsg);
    itxt.key_input(KeyInput::Pressed(KeyCode::KeyA, Some("a".into()), true), &mut gmsg);
    itxt.key_input(KeyInput::Released(KeyCode::KeyA), &mut gmsg);
    assert_eq!(
        direct_msgs(&rxmsg),
        vec![
            MsgDirect::NoteOn(RIGHT1 as i16, 60),
            MsgDirect::NoteOff(RIGHT1 as i16, 60)
        ]
    );
    assert!(itxt.get_input_text(1000.0, 10.0).0.is_empty());

    // 鳴らしたまま Esc で出ると、すべて止める
    itxt.key_input(KeyInput::Pressed(KeyCode::KeyS, Some("s".into()), false), &mut gmsg);
    type_key(&mut itxt, KeyCode::Escape, "\u{1b}");
    assert!(!itxt.is_direct_mode());
    assert_eq!(
        direct_msgs(&rxmsg),
        vec![MsgDirect::NoteOn(RIGHT1 as i16, 62), MsgDirect::AllOff]
    );
}

/// ファイルから読み込んだ行と同じ経路（set_command）で、`dp` で入り `dp.off` で出る
#[test]
fn direct_mode_by_command() {
    use crate::cmd::input_txt::{InputText, KeyInput};
    let (txmsg, rxmsg) = std::sync::mpsc::channel();
    let mut itxt = InputText::new(txmsg);
    let mut gmsg = Vec::new();
    itxt.set_command("dp".to_string(), &mut gmsg);
    assert!(itxt.is_direct_mode());
    itxt.key_input(KeyInput::Pressed(KeyCode::KeyA, Some("a".into()), false), &mut gmsg);
    itxt.set_command("dp.off".to_string(), &mut gmsg);
    assert!(!itxt.is_direct_mode());
    let msgs: Vec<MsgDirect> = rxmsg
        .try_iter()
        .filter_map(|m| match m {
            ElpsMsg::Direct(d) => Some(d),
            _ => None,
        })
        .collect();
    assert_eq!(
        msgs,
        vec![MsgDirect::NoteOn(RIGHT1 as i16, 60), MsgDirect::AllOff]
    );
    itxt.set_command("directplay".to_string(), &mut gmsg);
    assert!(itxt.is_direct_mode());
    itxt.set_command("directplay.off".to_string(), &mut gmsg);
    assert!(!itxt.is_direct_mode());
}
