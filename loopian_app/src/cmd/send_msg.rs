//  Created by Hasebe Masahiko on 2023/12/30.
//  Copyright (c) 2023 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use super::seq_stock::*;
use crate::common::lpnlib::*;
use std::sync::mpsc;

pub struct MessageSender {
    msg_hndr: mpsc::Sender<ElpsMsg>,
    muted: bool, // 送らない
}

impl MessageSender {
    pub fn new(msg_hndr: mpsc::Sender<ElpsMsg>) -> Self {
        Self {
            msg_hndr,
            muted: false,
        }
    }
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }
    pub fn send_msg_to_elapse(&self, msg: ElpsMsg) {
        if self.muted {
            return;
        }
        if let Err(e) = self.msg_hndr.send(msg) {
            println!("Something happened on MPSC for Elps! {e}");
        }
    }
    pub fn send_all_vari_and_phrase(&self, part: usize, gdt: &SeqDataStock) {
        for i in 0..MAX_VARIATION {
            if i == 0 {
                // Normal の場合、Phrase が空でない、do_loop の場合のみ送信
                if let Some(_pdt) = gdt
                    .get_pdstk(part, PhraseAs::Normal)
                    .filter(|p| !p.get_phr().is_empty())
                {
                    self.send_phrase_to_elapse(part, PhraseAs::Normal, PhrStart::Resend, gdt);
                }
            } else {
                self.send_phrase_to_elapse(part, PhraseAs::Variation(i), PhrStart::default(), gdt);
            }
        }
    }
    /// そのパートの Normal と variation のうち、入力のあるものを送る
    pub fn send_part_to_elapse(&self, part: usize, start: PhrStart, gdt: &SeqDataStock) {
        for i in 0..MAX_VARIATION {
            let vari = if i == 0 {
                PhraseAs::Normal
            } else {
                PhraseAs::Variation(i)
            };
            let mut msg = gdt.get_phrase(part, i).get_final(part as i16, Some(vari));
            if let ElpsMsg::Phr(_, dt) = &mut msg
                && !dt.evts.is_empty()
            {
                dt.start = start;
                self.send_msg_to_elapse(msg);
            }
        }
    }
    pub fn send_phrase_to_elapse(
        &self,
        part: usize,
        vari: PhraseAs,
        start: PhrStart,
        gdt: &SeqDataStock,
    ) {
        if let Some(pdt) = gdt.get_pdstk(part, vari.clone()) {
            let mut msg = pdt.get_final(part as i16, Some(vari));
            if let ElpsMsg::Phr(_, dt) = &mut msg {
                dt.start = start;
            }
            self.send_msg_to_elapse(msg);
        }
    }
    pub fn send_pedal_to_elapse(&self, part: usize, start: PhrStart, gdt: &SeqDataStock) {
        let mut msg = gdt.get_pdlstk(part).get_final(part as i16, None);
        if let ElpsMsg::Phr(_, dt) = &mut msg {
            dt.start = start;
        }
        self.send_msg_to_elapse(msg);
    }
    pub fn clear_phrase_to_elapse(&self, part: usize) {
        self.send_msg_to_elapse(ElpsMsg::PhrX(part as i16));
    }
    /// msr: 小節の予定から送るとき、始める小節
    pub fn send_composition_to_elapse(&self, part: usize, msr: Option<i32>, gdt: &SeqDataStock) {
        let mut cmsg = gdt.get_cdstk(part).get_final(part as i16, None);
        if let ElpsMsg::Cmp(_c0, cv) = &mut cmsg {
            if let Some(msr) = msr {
                cv.measure = msr as i16;
                self.send_msg_to_elapse(cmsg);
            } else if cv.evts.is_empty() {
                self.send_msg_to_elapse(ElpsMsg::CmpX(part as i16));
                println!("Part {part} Composition: No Data!");
            } else {
                self.send_msg_to_elapse(cmsg)
            }
        }
    }
}
