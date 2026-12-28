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
}

impl MessageSender {
    pub fn new(msg_hndr: mpsc::Sender<ElpsMsg>) -> Self {
        Self { msg_hndr }
    }
    pub fn send_msg_to_elapse(&self, msg: ElpsMsg) {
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
    pub fn send_pedal_to_elapse(&self, part: usize, gdt: &SeqDataStock) {
        self.send_msg_to_elapse(gdt.get_pdlstk(part).get_final(part as i16, None));
    }
    pub fn clear_phrase_to_elapse(&self, part: usize) {
        self.send_msg_to_elapse(ElpsMsg::PhrX(part as i16));
    }
    pub fn send_composition_to_elapse(&self, part: usize, gdt: &SeqDataStock) {
        let cdt = gdt.get_cdstk(part).get_final(part as i16, None);
        let cmsg = cdt.clone();
        if let ElpsMsg::Cmp(_c0, cv) = cdt {
            if cv.evts.is_empty() {
                self.send_msg_to_elapse(ElpsMsg::CmpX(part as i16));
                println!("Part {part} Composition: No Data!");
            } else {
                self.send_msg_to_elapse(cmsg)
            }
        }
    }
}
