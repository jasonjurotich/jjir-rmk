//! One board: the processor with a firmware file, and its chip.

use std::cell::RefCell;
use std::rc::Rc;

use flashfiles::uf2;
use zmu_cortex_m::Processor;
use zmu_cortex_m::bus::Bus;
use zmu_cortex_m::core::exception::{Exception, ExceptionHandling};
use zmu_cortex_m::core::fault::FaultTrapMode;
use zmu_cortex_m::core::register::{BaseReg, Ipsr};
use zmu_cortex_m::core::reset::Reset;
use zmu_cortex_m::executor::Executor;
use zmu_cortex_m::memory::ram::RAM;

use crate::chip::{Chip, Dma, OnBus, SECRETS};
use crate::missing;

const RAM_START: u32 = 0x2000_0000;
const RAM_SIZE: usize = 256 * 1024;
/// corne/build.rs: the stack grows down to here, below the variables.
const STACK_END: u32 = RAM_START + 8;
/// Set pending, interrupts 0 to 31.
const PEND: u32 = 0xE000_E200;
const INTERRUPTS: usize = 64;

pub struct Board {
  pub name: &'static str,
  pub chip: Rc<RefCell<Chip>>,
  /// Restarts and why: time and reason.
  pub restarts: Vec<(u64, String)>,
  /// The least free stack ever, in bytes.
  pub stack_left: u32,
  /// Where the program was at the last restart: code addresses on its stack.
  pub trail: Vec<u32>,
  /// No power.
  pub off: bool,
  /// It asked for the drive that takes `.uf2` files.
  pub in_bootloader: bool,
  /// The program stands still; time goes on.
  pub hung: bool,
  flash: Vec<u8>,
  processor: Processor,
  /// Added to the processor's own cycle count.
  offset: u64,
  /// What WFE looks at: something happened since the last one.
  woken: bool,
  asleep: bool,
  lines: u64,
}

impl Board {
  /// `file`: a `.uf2` file. The board starts at time `now`.
  pub fn new(name: &'static str, file: &[u8], id: u32, now: u64) -> Self {
    let pages = uf2::read(file).expect("a .uf2 file");
    let mut flash = vec![0xFF; SECRETS as usize];
    for (at, page) in &pages {
      flash[*at as usize..][..page.len()].copy_from_slice(page);
    }
    let start = *pages.keys().next().expect("a program");
    let mut chip = Chip::new(id);
    chip.now = now;
    let chip = Rc::new(RefCell::new(chip));
    let processor = processor(&flash, start, &chip);
    Self {
      name,
      chip,
      restarts: vec![],
      stack_left: u32::MAX,
      trail: vec![],
      off: false,
      in_bootloader: false,
      hung: false,
      flash,
      processor,
      offset: now,
      woken: false,
      asleep: false,
      lines: 0,
    }
  }

  /// Other firmware, same secrets.
  pub fn flash(&mut self, file: &[u8]) {
    let new = Self::new(self.name, file, 0, 0);
    self.flash = new.flash;
    self.restart("new firmware");
  }

  pub fn restart(&mut self, why: &str) {
    self.trail = self.trail();
    assert!(self.restarts.len() < 10, "{} restarts forever", self.name);
    let chip = self.chip.borrow().restarted(why);
    self.in_bootloader = self.chip.borrow().wants_bootloader();
    self.off = self.in_bootloader;
    self.restarts.push((chip.now, why.to_string()));
    self.offset = chip.now;
    self.chip = Rc::new(RefCell::new(chip));
    let start = self.processor.vtor;
    self.processor = processor(&self.flash, start, &self.chip);
    self.woken = false;
    self.hung = false;
    self.asleep = false;
    self.lines = 0;
  }

  fn trail(&mut self) -> Vec<u32> {
    let stack = self.processor.get_msp();
    let code = self.processor.vtor..SECRETS;
    let sram = &mut self.processor.sram;
    let words = (stack..).step_by(4).take_while(|a| *a < 0x2002_0008);
    words
      .filter_map(|at| sram.read32(at).ok())
      .filter(|word| word % 2 == 1 && code.contains(word))
      .take(40)
      .collect()
  }

  /// Takes the power away, or gives it back.
  pub fn power(&mut self, on: bool) {
    if on {
      self.restart("power");
    }
    self.off = !on;
  }

  pub fn run_until(&mut self, end: u64) {
    if self.off {
      self.chip.borrow_mut().now = end;
      return;
    }
    loop {
      let mut chip = self.chip.borrow_mut();
      if chip.stall > 0 {
        self.offset += std::mem::take(&mut chip.stall);
      }
      let now = self.processor.cycle_count + self.offset;
      chip.now = now;
      if chip.next() <= now {
        chip.catch_up();
      }
      if chip.is_off() {
        if chip.wakes() {
          drop(chip);
          self.restart("woken");
          continue;
        }
        chip.now = end;
        drop(chip);
        self.offset += end.saturating_sub(now);
        return;
      }
      let traffic = std::mem::take(&mut chip.dma);
      let restart = chip.restart.take();
      let lines = chip.changed_lines();
      let next = chip.next();
      drop(chip);

      // First, because nothing announces the same change twice.
      if let Some(lines) = lines {
        self.lines = lines;
      }
      if let Some(why) = restart {
        self.restart(why);
        continue;
      }
      if !traffic.is_empty() {
        self.memory_traffic(traffic);
        continue;
      }
      if self.lines != 0 {
        self.interrupt();
      }
      if now >= end {
        return;
      }
      if self.hung {
        self.offset += next.min(end).max(now + 1) - now;
        continue;
      }
      if self.asleep {
        if self.processor.pending_exception_count == 0 {
          self.offset += next.min(end).max(now + 1) - now;
          continue;
        }
        self.asleep = false;
      }
      self.step(now);
    }
  }

  fn step(&mut self, now: u64) {
    const WFE: u16 = 0xBF20;
    let at = self.processor.get_pc() as usize;
    let instruction = self.flash.get(at..at + 2);
    if instruction == Some(&WFE.to_le_bytes())
      && !std::mem::take(&mut self.woken)
    {
      self.asleep = true;
    }
    let before = self.processor.cycle_count;
    if self.asleep && self.processor.pending_exception_count == 0 {
      // The instruction ends when something happens.
      self.woken = true;
      return;
    }
    self.asleep = false;
    self.remember_pending();
    let half = |at: usize| {
      let bytes = self.flash.get(at..).and_then(|f| f.first_chunk());
      bytes.map_or(0, |b| u16::from_le_bytes(*b))
    };
    if !missing::step(&mut self.processor, half(at), half(at + 2)) {
      self.processor.step();
    }
    self.woken |= self.processor.psr.get_isr_number() != 0;
    let spent = self.processor.cycle_count - before;
    self.chip.borrow_mut().used.processor += spent;
    let stack = self.processor.get_msp();
    self.stack_left = self.stack_left.min(stack.saturating_sub(STACK_END));
    if let Some(trap) = self.processor.take_pending_fault_trap() {
      panic!("{} at {now}: {trap}\n{}", self.name, self.processor);
    }
  }

  /// The emulator forgets an interrupt that the program itself asked for
  /// (register STIR) as soon as the program clears any other one.
  fn remember_pending(&mut self) {
    let processor = &mut self.processor;
    if processor.pending_exception_count == 0 {
      return;
    }
    for n in 0..INTERRUPTS {
      if processor.exception_pending(Exception::Interrupt { n }) {
        processor.nvic_interrupt_pending[n / 32] |= 1 << (n % 32);
      }
    }
  }

  /// Hands over the interrupts that ask; one that is being served, and still
  /// asks afterwards, comes again.
  fn interrupt(&mut self) {
    for n in (0..INTERRUPTS).filter(|n| self.lines >> n & 1 != 0) {
      let who = Exception::Interrupt { n };
      let processor = &mut self.processor;
      if !processor.exception_active(who) && !processor.exception_pending(who) {
        let at = PEND + 4 * (n as u32 / 32);
        processor.write32(at, 1 << (n % 32)).expect("a register");
      }
    }
  }

  fn memory_traffic(&mut self, traffic: Vec<Dma>) {
    for item in traffic {
      match item {
        Dma::Write { at, data } => self.write(at, &data),
        Dma::Send { at, len } => {
          let data = self.read(at, len);
          self.chip.borrow_mut().send(data);
        }
        Dma::UsbIn { ep, at, len } => {
          let data = self.read(at, len);
          self.chip.borrow_mut().usb_loaded(ep, data);
        }
      }
    }
  }

  fn read(&self, at: u32, len: usize) -> Vec<u8> {
    let sram = &self.processor.sram;
    let ends = [at, at + len as u32 - u32::from(len > 0)];
    assert!(ends.iter().all(|a| sram.in_range(*a)), "{at:#x} not in RAM");
    (at..)
      .take(len)
      .map(|a| sram.read8(a).unwrap_or(0))
      .collect()
  }

  fn write(&mut self, at: u32, data: &[u8]) {
    for (at, byte) in (at..).zip(data) {
      assert!(self.processor.sram.in_range(at), "{at:#x} not in RAM");
      let _ = self.processor.sram.write8(at, *byte);
    }
  }
}

fn processor(flash: &[u8], start: u32, chip: &Rc<RefCell<Chip>>) -> Processor {
  let mut processor = Processor::new();
  // The emulator keeps 496 interrupts; it looks at all of them each time.
  processor.exceptions.retain(|n, _| *n < 16 + INTERRUPTS);
  processor.sram = RAM::new_with_fill(RAM_START, RAM_SIZE, 0xCD);
  processor.device(Some(Box::new(OnBus(chip.clone()))));
  processor.fault_trap_mode(FaultTrapMode::all());
  processor.flash_memory(flash.len(), flash);
  processor.cache_instructions();
  processor.vtor = start;
  processor.reset().expect("a start table");
  processor.running = true;
  processor
}
