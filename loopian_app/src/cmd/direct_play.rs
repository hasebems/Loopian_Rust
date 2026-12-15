//  Created by Hasebe Masahiko on 2026/12/14.
//  Copyright (c) 2026 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use nannou::prelude::KeyCode;

use crate::common::lpnlib::MsgDirect;

//*******************************************************************
//      Direct Play
//*******************************************************************
/// ダイレクト演奏: モードの中で、音のキーを押している間だけ鳴らす
/// `!directplay` / `!dp` でモードに入り、Esc で出る
/// 中段 A〜K が d〜+d、上段 W,E,T,Y,U が di,ri,fi,si,li。Q で 1 オクターブ下、I で 1 オクターブ上
pub struct DirectPlay {
    active: bool,                  // モードの中か
    held: Vec<(KeyCode, i16, u8)>, // 鳴らしているキーと、送った (part, note)
    oct_down: bool,                // Q を押している
    oct_up: bool,                  // I を押している
}
impl DirectPlay {
    pub fn new() -> Self {
        Self {
            active: false,
            held: Vec::new(),
            oct_down: false,
            oct_up: false,
        }
    }
    pub fn is_active(&self) -> bool {
        self.active
    }
    pub fn enter(&mut self) {
        self.active = true;
    }
    /// モードから出る。鳴らしている音があれば、すべて止めるメッセージを返す
    pub fn exit(&mut self) -> Option<MsgDirect> {
        self.active = false;
        if self.held.is_empty() {
            None
        } else {
            self.held.clear();
            Some(MsgDirect::AllOff)
        }
    }
    /// 音のキーなら、base_note からの半音数を返す
    fn semitone(key: &KeyCode) -> Option<i32> {
        match key {
            KeyCode::KeyA => Some(0),  // d
            KeyCode::KeyW => Some(1),  // di
            KeyCode::KeyS => Some(2),  // r
            KeyCode::KeyE => Some(3),  // ri
            KeyCode::KeyD => Some(4),  // m
            KeyCode::KeyF => Some(5),  // f
            KeyCode::KeyT => Some(6),  // fi
            KeyCode::KeyG => Some(7),  // s
            KeyCode::KeyY => Some(8),  // si
            KeyCode::KeyH => Some(9),  // l
            KeyCode::KeyU => Some(10), // li
            KeyCode::KeyJ => Some(11), // t
            KeyCode::KeyK => Some(12), // +d
            _ => None,
        }
    }
    /// Q・I の押下状態を覚える。モードの外でも覚える（Q を押したままモードに入ってもよい）
    pub fn oct_key(&mut self, key: &KeyCode, pressed: bool) {
        match key {
            KeyCode::KeyQ => self.oct_down = pressed,
            KeyCode::KeyI => self.oct_up = pressed,
            _ => (),
        }
    }
    /// 音のキーを押した（モードの中で呼ぶ）。Note On のメッセージを返す
    /// part・base_note はその時点の入力パートのもの
    pub fn note_key_pressed(
        &mut self,
        key: &KeyCode,
        part: usize,
        base_note: i32,
    ) -> Option<MsgDirect> {
        let semitone = Self::semitone(key)?;
        if self.held.iter().any(|(k, _, _)| k == key) {
            return None; // すでに鳴らしている
        }
        let oct = match (self.oct_down, self.oct_up) {
            (true, false) => -12,
            (false, true) => 12,
            _ => 0, // 両方押しているときは、ずらさない
        };
        let note = u8::try_from(base_note + semitone + oct).ok()?;
        let part = part as i16;
        self.held.push((*key, part, note));
        Some(MsgDirect::NoteOn(part, note))
    }
    /// 音のキーを離した。鳴らしていたキーなら Note Off のメッセージを返す
    pub fn note_key_released(&mut self, key: &KeyCode) -> Option<MsgDirect> {
        let idx = self.held.iter().position(|(k, _, _)| k == key)?;
        let (_, part, note) = self.held.remove(idx);
        Some(MsgDirect::NoteOff(part, note))
    }
    /// window がアクティブでなくなった。Q・I も離したことにして、すべて止める（モードはそのまま）
    /// （キーを離したイベントが来ないことがあるので、演奏スレッドの音も確実に止める）
    pub fn focus_lost(&mut self) -> MsgDirect {
        self.held.clear();
        self.oct_down = false;
        self.oct_up = false;
        MsgDirect::AllOff
    }
}
