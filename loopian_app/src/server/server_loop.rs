//  Created by Hasebe Masahiko on 2024/07/12.
//  Copyright (c) 2024 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
#[cfg(feature = "raspi")]
use rppal::gpio::{Gpio, InputPin, Level};
#[cfg(feature = "raspi")]
use std::error::Error;
use std::fs;
use std::io;
use std::sync::{mpsc, mpsc::*};
use std::time::Duration;

//use crate::cmd::cmdparse;
use crate::gen_elapse_thread;
//use crate::graphic::guiev::GuiEv;
use crate::cmd::input_txt::InputText;
use crate::common::lpnlib::*;

//Raspberry Pi5 pin
#[cfg(feature = "raspi")]
pub const RASPI_PIN_FOR_QUIT: u8 = 26;
#[cfg(feature = "raspi")]
pub const RASPI_PIN_FOR_RECONNECT: u8 = 16;

/// CUI モードで、入力を待ちながら休む時間
const CUI_WAIT: Duration = Duration::from_millis(10);

pub struct LoopianServer {
    ui_hndr: mpsc::Receiver<UiMsg>,
    itxt: InputText,
}
impl LoopianServer {
    pub fn new() -> Self {
        let (txmsg, rxui) = gen_elapse_thread();
        Self {
            ui_hndr: rxui,
            itxt: InputText::new(txmsg),
        }
    }
    fn read_from_midi(&mut self) -> u8 {
        loop {
            match self.ui_hndr.try_recv() {
                Ok(msg) => {
                    self.itxt.sync_during_play(&msg);
                    if let UiMsg::ChangePtn(ptn) = msg {
                        self.get_pcmsg_from_midi(ptn);
                        return ptn;
                    }
                }
                Err(TryRecvError::Disconnected) => break, // Wrong!
                Err(TryRecvError::Empty) => break,
            }
        }
        NO_MIDI_VALUE
    }
    /// 標準入力の CUI モード中も、ElapseStack からの再生状態を取りこぼさず反映する
    fn sync_during_play_from_queue(&mut self) {
        while let Ok(msg) = self.ui_hndr.try_recv() {
            self.itxt.sync_during_play(&msg);
        }
    }
    fn get_pcmsg_from_midi(&mut self, pc_num: u8) {
        // MIDI PC Message (0-127)
        println!("Get Command!: {:?}", pc_num);
        if pc_num < MAX_PATTERN_NUM {
            // `!msr(M)` のブロックは、小節の予定に入る
            let path = format!("pattern/{pc_num}.lpn");
            println!("Pattern File: {}", path);
            match fs::read_to_string(path) {
                Ok(content) => {
                    self.itxt.set_loaded_text(pc_num.to_string(), &content);
                    self.itxt.set_command("!t".to_string(), &mut Vec::new());
                }
                Err(_err) => println!("Can't open a file"),
            }
        }
    }
    /// 標準入力から受け取った 1 行を実行する
    fn input_line(&mut self, input: &str) {
        if input.starts_with('!') {
            let lines = self.itxt.get_scroll_lines().len();
            self.itxt.set_command(input.to_string(), &mut Vec::new());
            for (_, _, text) in self.itxt.get_scroll_lines().iter().skip(lines) {
                println!("{}", text);
            }
        } else if let Some(answer) = self.itxt.put_and_get_responce(input) {
            println!("{}", answer.0);
        }
    }
    /// 標準入力を読むスレッドを作る。読むのを待つ間も、小節の予定を送れるようにするため
    fn gen_stdin_thread() -> Receiver<String> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in io::stdin().lines() {
                let line = line.expect("Failed to read line.");
                if tx.send(line.trim().to_string()).is_err() {
                    break;
                }
            }
        });
        rx
    }
}
pub fn cui_loop() {
    let mut srv = LoopianServer::new();
    let mut stdin: Option<Receiver<String>> = None; // CUI モードの標準入力
    // Raspberry Pi5 のピン配の初期設定
    #[cfg(feature = "raspi")]
    let pinq = get_rasp_pin(RASPI_PIN_FOR_QUIT);
    #[cfg(feature = "raspi")]
    let pinr = get_rasp_pin(RASPI_PIN_FOR_RECONNECT);
    #[cfg(feature = "raspi")]
    let mut reconnect_sw = false;
    loop {
        // 小節の予定を、再生に合わせて送る
        srv.itxt.auto_load_command(&mut Vec::new());
        if let Some(rx) = &stdin {
            // 標準入力から文字列を受け取る（なければ少し休む）
            srv.sync_during_play_from_queue();
            match rx.recv_timeout(CUI_WAIT) {
                Ok(input) if input == "q" || input == "quit" => break, // 終了
                Ok(input) => srv.input_line(&input),
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => stdin = None, // 標準入力が閉じた
            }
        } else {
            //  Read imformation from StackElapse/Gpio
            let rtn = srv.read_from_midi();
            if rtn == MAX_PATTERN_NUM {
                break; // 終了
            } else if rtn == MAX_PATTERN_NUM + 1 {
                stdin = Some(LoopianServer::gen_stdin_thread());
            }
            #[cfg(feature = "raspi")]
            {
                if let Ok(ref pin) = pinq {
                    if pin.read() == Level::Low {
                        // Gpio Button を押されたら終了
                        break;
                    }
                }
                if let Ok(ref pin) = pinr {
                    let lvl = pin.read();
                    if lvl == Level::Low && !reconnect_sw {
                        // reconnect
                        srv.itxt.send_reconnect();
                        reconnect_sw = true;
                    } else if lvl == Level::High {
                        reconnect_sw = false;
                    }
                }
            }
        }
    }
}
#[cfg(feature = "raspi")]
pub fn get_rasp_pin(pin: u8) -> Result<InputPin, Box<dyn Error>> {
    let gpio = Gpio::new()?;
    Ok(gpio.get(pin)?.into_input())
}
