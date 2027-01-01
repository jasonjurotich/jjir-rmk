//! The half: one exchange per key event, radio off in between.

use core::pin::pin;

use embassy_futures::select::select;
use embassy_time::{Duration, Instant, Timer, with_deadline};
use radiolink::{Event, Frame, Half, MAX_FRAME, MAX_PAYLOAD};
use seclink::wire::Wire;

use crate::{CHANNELS, Radio};

/// Two full frames are 8.3 ms on the air.
const REPLY: Duration = Duration::from_millis(10);
/// An answer begins 0.4 ms after the request. Without one by now it is not
/// coming, and listening costs the most battery.
const BEGIN: Duration = Duration::from_micros(1500);
/// Without a session both frames are short; listening costs the most battery.
const REPLY_OPEN: Duration = Duration::from_millis(4);
/// With no key pressed the half asks the dongle for news. The sealed sign of
/// life in `seclink` normally comes earlier and does the same.
const IDLE: Duration = Duration::from_millis(1200);
/// The same while the keys are being agreed on, so that takes no longer than
/// it must, but only for a while: a refused half must not empty its battery.
const HURRY: Duration = Duration::from_millis(8);
const HURRY_FOR: Duration = Duration::from_secs(4);
/// An open session stays for this long without an answer, on its channel, and
/// keeps the keys that were pressed. Longer than `GONE` of the dongle: if that
/// has forgotten the session it says so, and a new one starts at once.
const HOLD: Duration = Duration::from_millis(5000);
/// After so many quick tries the pauses get longer.
const QUICK_TRIES: u32 = 25;
/// Without a session, after so many failures the channel may be the problem.
const TRY_OTHER_CHANNELS: u32 = 6;
/// How often to wait for a busy channel (the other half, or a neighbour)
/// before that counts as a failure.
const BUSY_TRIES: usize = 12;
/// Longest pause between rounds of attempts, by the time since the last answer.
/// A key press ends the pause.
const PAUSES_MS: [(Duration, u64); 2] = [
  (NEAR, 60),
  // From here on at normal strength: the dongle is gone, save the battery.
  (Duration::from_secs(75), 1000),
];
const LONG_PAUSE_MS: u64 = 8000;
/// For so long the dongle is most likely where it was: it changes its channel
/// only when it has lost both halves.
const NEAR: Duration = Duration::from_secs(15);

enum Outcome {
  Data,
  Quiet,
  NoAnswer,
}

/// Never returns. `app` is up while the session is keyed.
pub async fn run_half(
  mut radio: impl Radio,
  net: u32,
  id: u8,
  wire: &Wire,
  app: &Wire,
) -> ! {
  let mut link = Half::new(net, id, radio.random());
  let mut opened = Instant::now();
  let mut answered = opened;
  let mut channel = 0;
  // Where the last answer came from.
  let mut home = 0;
  let mut more = false;
  // Failures since the last answer, over all sessions.
  let mut lost = 0u32;
  // Those without a session.
  let mut searched = 0u32;
  radio.tune(channel);

  loop {
    if wire.restart_wanted() {
      wire.bring_down();
      link = Half::new(net, id, radio.random());
    }
    load(&mut link, wire);
    // After a failure the next try comes at once, to notice a lost dongle soon.
    if !link.is_busy() && !more && lost == 0 {
      radio.rest();
      let hurry = !app.is_up() && opened.elapsed() < HURRY_FOR;
      let wait = if hurry { HURRY } else { IDLE };
      select(Timer::after(wait), wire.wait_outgoing()).await;
      load(&mut link, wire);
    }

    // At full strength when something was lost, but a half that finds no dongle
    // for a minute saves its battery.
    let again = lost > 0 && answered.elapsed() < PAUSES_MS[1].0;
    radio.set_strength(app.told(), again);
    let was_up = link.is_up();
    let outcome = exchange(&mut radio, &mut link, wire).await;
    if was_up && !link.is_up() {
      wire.bring_down();
    } else if !was_up && link.is_up() {
      wire.bring_up();
      opened = Instant::now();
    }
    more = matches!(outcome, Outcome::Data);
    if !matches!(outcome, Outcome::NoAnswer) {
      lost = 0;
      searched = 0;
      answered = Instant::now();
      home = channel;
      continue;
    }

    lost = lost.saturating_add(1);
    let silent = answered.elapsed();
    if link.is_up() && silent > HOLD {
      link.give_up(radio.random());
      wire.bring_down();
    }
    if !link.is_up() {
      searched = searched.saturating_add(1);
    }
    if searched >= TRY_OTHER_CHANNELS {
      channel = next_channel(channel, home, searched, silent);
      radio.tune(channel);
    }
    radio.rest();
    // Random, so two halves that collided do not collide again. Every channel
    // gets a quick try per round; the rounds get further apart.
    let longest = PAUSES_MS
      .iter()
      .find(|(until, _)| silent < *until)
      .map_or(LONG_PAUSE_MS, |(_, pause)| *pause);
    let round = searched / CHANNELS as u32;
    let pause = if link.is_up() {
      if lost < QUICK_TRIES { 3 } else { 20 }
    } else if !searched.is_multiple_of(CHANNELS as u32) {
      3
    } else {
      (4u64 << round.min(16)).min(longest)
    };
    let pause = 500 + u64::from(radio.random()) % (pause * 1000);
    if link.is_up() {
      Timer::after_micros(pause).await;
    } else {
      select(Timer::after_micros(pause), app.wait_poke()).await;
    }
  }
}

/// Soon after the last answer every second try is where that came from.
fn next_channel(now: usize, home: usize, n: u32, silent: Duration) -> usize {
  if silent >= NEAR {
    (now + 1) % CHANNELS
  } else if n.is_multiple_of(2) {
    home
  } else {
    (home + 1 + n as usize / 2 % (CHANNELS - 1)) % CHANNELS
  }
}

fn load(link: &mut Half, wire: &Wire) {
  if link.can_load() {
    let mut bytes = [0; MAX_PAYLOAD];
    let n = wire.collect(&mut bytes);
    link.load(&bytes[..n]);
  }
}

/// One frame that begins before `begin` and ends before `end`.
async fn listen<R: Radio>(
  radio: &mut R,
  buf: &mut [u8; MAX_FRAME],
  begin: Instant,
  end: Instant,
) -> Option<usize> {
  let mut frame = pin!(radio.receive(buf));
  if let Ok(n) = with_deadline(begin, frame.as_mut()).await {
    return Some(n);
  }
  if !R::arriving() {
    return None;
  }
  with_deadline(end, frame).await.ok()
}

async fn exchange<R: Radio>(
  radio: &mut R,
  link: &mut Half,
  wire: &Wire,
) -> Outcome {
  let mut buf = [0; MAX_FRAME];
  let n = link.request().encode(&mut buf);
  let mut sent = false;
  for _ in 0..BUSY_TRIES {
    sent = radio.transmit(&buf[..n]).await;
    if sent {
      break;
    }
    Timer::after_micros(200 + u64::from(radio.random()) % 1500).await;
  }
  if sent {
    let sent = Instant::now();
    let deadline = sent + if link.is_up() { REPLY } else { REPLY_OPEN };
    while let Some(n) = listen(radio, &mut buf, sent + BEGIN, deadline).await {
      let Some(frame) = Frame::decode(&buf[..n]) else {
        continue;
      };
      if !link.is_reply(&frame) {
        continue;
      }
      return match link.on_reply(&frame, wire.room(), radio.random()) {
        Event::Data(data) => {
          wire.deliver(data);
          Outcome::Data
        }
        Event::Reset | Event::None => Outcome::Quiet,
      };
    }
  }
  Outcome::NoAnswer
}
