//! The Luau runtime for missions: one sandboxed `mlua::Lua`, the scripts in assets/missions/*.luau.
//!
//! A running script is a coroutine. Every game function it calls (the names in `PRELUDE`) yields
//! `(name, args...)` to Rust; missions.rs does it and resumes the script with `(true, results...)`,
//! or `(false, message)`, which raises the error at the script's line. A wait (`wait_goto`,
//! `dialog`...) is a call like any other, only resumed once its condition holds, a frame or more
//! later. So a mission reads top to bottom:
//!
//!     dialog("Jake", { "Steal me a car." })
//!     objective("Steal an expensive car")
//!     local car, worth = wait_steal({ cars = { sports = 1500 } })
//!
//! The sandbox: globals and libraries are read-only, every run gets its own environment table,
//! and `os`, `require`, `loadstring` are gone (Luau has no `io`). A script that runs too long
//! without waiting (an endless loop) is stopped with an error.

use mlua::{Function, Lua, MultiValue, Table, Thread, Value, VmState};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Interrupts (Luau checks at calls and loop ends) one frame may take before the script is
/// stopped as hung.
const STEPS_PER_FRAME: u32 = 200_000;

/// Each of these is a game function in a script's globals: it yields its name and arguments to
/// missions.rs. The waits among them return only once their condition holds.
pub const CALLS: &[&str] = &[
    // waits
    "dialog", "wait_frame", "wait_goto", "wait_steal", "wait_deliver", "wait_kill", "wait_wanted", "wait_stop", "wait_pick_up", "wait_enter", "wait_hand_over", "wait_arrive",
    // the rest return at once
    "objective", "target", "timer", "time_left", "reward", "unlock", "fail", "passed", "stay_in_car", "let_out", "drop_off", "crash_costs",
    "player_name", "player_pos", "nearest_garage", "nearest_phone", "kerb_near", "road_cells", "spawn_car", "spawn_person", "defs", "hospital", "spawn_patient",
    "mark", "unmark", "rings_at", "wanted", "spawn_guard", "spawn_target", "flee_in", "give_gun",
    "walk_to", "position", "set_look", "crashes", "road_block", "spawn_object", "carry", "alarm",
    "rings_after", "drive_to", "remove",
    "street_job", "line_up", "to_go", "pace", "lend_gun",
    // answered here (`resume`), not by missions.rs
    "script",
];

const PRELUDE: &str = r#"
local yield, pack, unpack = coroutine.yield, table.pack, table.unpack
local function call(name, ...)
    local r = pack(yield(name, ...))
    -- level 3: the script's line that called the game function
    if not r[1] then error(r[2], 3) end
    return unpack(r, 2, r.n)
end
for _, name in CALLS do
    _G[name] = function(...) return call(name, ...) end
end
CALLS = nil
-- built on wait_frame, which returns the frame's seconds
function wait_seconds(s)
    while s > 0 do s -= wait_frame() end
end
function wait_until(done)
    while not done() do wait_frame() end
end
vec = vector.create
os, require, loadstring, getfenv, setfenv = nil, nil, nil, nil, nil
"#;

/// The VM and the scripts' sources, by name (file stem).
#[derive(bevy::prelude::Resource)]
pub struct Scripts {
    lua: Lua,
    pub(crate) sources: Vec<(String, String)>,
    steps: Arc<AtomicU32>,
}

/// What a resumed script did.
#[derive(Debug)]
pub enum Resumed {
    /// It called a game function.
    Call(String, MultiValue),
    /// It ran to its end, returning this (the MISSION PASSED line, if any).
    Ended(Option<String>),
    /// "file:line: message".
    Error(String),
}

impl Scripts {
    pub fn new(sources: Vec<(String, String)>) -> Scripts {
        let lua = Lua::new();
        let steps = Arc::new(AtomicU32::new(0));
        let counter = steps.clone();
        lua.set_interrupt(move |_| {
            if counter.fetch_add(1, Ordering::Relaxed) > STEPS_PER_FRAME {
                return Err(mlua::Error::runtime("ran too long without waiting (an endless loop?)"));
            }
            Ok(VmState::Continue)
        });
        let setup = || -> mlua::Result<()> {
            lua.globals().set("CALLS", CALLS)?;
            lua.load(PRELUDE).set_name("=prelude").exec()?;
            lua.sandbox(true)
        };
        setup().expect("the script prelude");
        Scripts { lua, sources, steps }
    }

    /// Every `*.luau` in `dir`, by file stem.
    pub fn load(dir: &str) -> Result<Scripts, String> {
        let mut sources = Vec::new();
        for file in crate::files::list(dir).map_err(|e| format!("{dir}: {e}"))? {
            if let Some(name) = file.strip_suffix(".luau") {
                let text = crate::files::read(&format!("{dir}/{file}")).map_err(|e| format!("{dir}/{file}: {e}"))?;
                sources.push((name.to_string(), text));
            }
        }
        sources.sort();
        Ok(Scripts::new(sources))
    }

    pub fn lua(&self) -> &Lua {
        &self.lua
    }

    /// The scripts' names, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.sources.iter().map(|(n, _)| n.as_str())
    }

    /// A coroutine running `name`; a syntax error is an `Err`.
    pub fn start(&self, name: &str) -> Result<Thread, String> {
        self.lua.create_thread(self.function(name)?).map_err(|e| message(&e))
    }

    /// `name` as a function, in its own environment.
    fn function(&self, name: &str) -> Result<Function, String> {
        let source = self.sources.iter().find(|(n, _)| n == name).map(|(_, s)| s).ok_or_else(|| format!("no script {name}"))?;
        let load = || -> mlua::Result<Function> {
            // writes stay in the run's table, reads fall through to the (read-only) globals
            let env: Table = self.lua.create_table()?;
            let meta = self.lua.create_table()?;
            meta.set("__index", self.lua.globals())?;
            env.set_metatable(Some(meta))?;
            self.lua.load(source).set_name(format!("@{name}.luau")).set_environment(env).into_function()
        };
        load().map_err(|e| message(&e))
    }

    /// The phones story mission `name` rings at (`rings_at`), and the missions it waits for
    /// (`rings_after`): its first game calls. Runs the script up to the first other call and drops
    /// it; the game functions only yield, so nothing happens in the game. None named, or a broken
    /// script (its error shows once it's played): empty.
    pub fn rings(&self, name: &str) -> (Vec<String>, Vec<String>) {
        self.new_frame();
        let (mut at, mut after) = (Vec::new(), Vec::new());
        let Ok(thread) = self.start(name) else { return (at, after) };
        let mut answer = MultiValue::new();
        while let Resumed::Call(call, args) = self.resume(&thread, answer) {
            let to = match call.as_str() {
                "rings_at" => &mut at,
                "rings_after" => &mut after,
                _ => break,
            };
            to.extend(args.iter().filter_map(|a| a.as_string().map(|s| s.to_string_lossy())));
            answer = MultiValue::from_iter([Value::Boolean(true)]);
        }
        (at, after)
    }

    /// A new frame: the hang guard starts counting again.
    pub fn new_frame(&self) {
        self.steps.store(0, Ordering::Relaxed);
    }

    /// Runs `thread` on, handing it `args`, until it calls a game function, ends or fails.
    /// `script(name)` is answered here: another script, for this one to call.
    pub fn resume(&self, thread: &Thread, mut args: MultiValue) -> Resumed {
        loop {
            match self.step(thread, args) {
                Resumed::Call(call, a) if call == "script" => {
                    let name = a.front().and_then(|v| v.as_string()).map(|s| s.to_string_lossy()).unwrap_or_default();
                    args = match self.function(&name) {
                        Ok(f) => MultiValue::from_iter([Value::Boolean(true), Value::Function(f)]),
                        Err(e) => MultiValue::from_iter([Value::Boolean(false), self.lua.create_string(e).map_or(Value::Nil, Value::String)]),
                    };
                }
                other => return other,
            }
        }
    }

    fn step(&self, thread: &Thread, args: MultiValue) -> Resumed {
        let out = match thread.resume::<MultiValue>(args) {
            Ok(out) => out,
            Err(e) => return Resumed::Error(message(&e)),
        };
        if !thread.is_resumable() {
            let line = match out.front() {
                Some(Value::String(s)) => Some(s.to_string_lossy()),
                _ => None,
            };
            return Resumed::Ended(line);
        }
        let mut out = out.into_iter();
        match out.next() {
            Some(Value::String(name)) => Resumed::Call(name.to_string_lossy(), out.collect()),
            other => Resumed::Error(format!("yielded {other:?}: only game functions may yield")),
        }
    }
}

/// An error as one line, "file:line: message".
pub fn message(e: &mlua::Error) -> String {
    let e = match e {
        mlua::Error::CallbackError { cause, .. } => cause.as_ref(),
        e => e,
    };
    let text = match e {
        mlua::Error::RuntimeError(m) | mlua::Error::SyntaxError { message: m, .. } => m.clone(),
        e => e.to_string(),
    };
    text.lines().next().unwrap_or("").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scripts(source: &str) -> Scripts {
        Scripts::new(vec![("t".into(), source.into())])
    }

    /// Resumes `t` from the start, answering every call with `true`, until it ends or fails;
    /// the calls it made.
    fn run(s: &Scripts, frames: u32) -> (Vec<String>, Resumed) {
        let thread = match s.start("t") {
            Ok(t) => t,
            Err(e) => return (Vec::new(), Resumed::Error(e)),
        };
        let mut calls = Vec::new();
        let mut args = MultiValue::new();
        for _ in 0..frames {
            s.new_frame();
            match s.resume(&thread, args) {
                Resumed::Call(name, _) => calls.push(name),
                done => return (calls, done),
            }
            args = MultiValue::from_iter([Value::Boolean(true), Value::Number(0.5)]);
        }
        panic!("still running: {calls:?}");
    }

    fn a_script_calls_game_functions_and_ends() {
        let s = scripts("objective('go')\nwait_seconds(1)\nreturn 'done'");
        let (calls, end) = run(&s, 10);
        assert_eq!(calls, ["objective", "wait_frame", "wait_frame"], "1 s at 0.5 s a frame");
        assert!(matches!(end, Resumed::Ended(Some(ref l)) if l == "done"), "{end:?}");
    }

    fn errors_name_the_file_and_line() {
        let (_, end) = run(&scripts("objective('a')\nlocal x = nil + 1"), 5);
        assert!(matches!(end, Resumed::Error(ref m) if m.starts_with("t.luau:2:")), "{end:?}");
        let (_, end) = run(&scripts("objective('a'\n"), 5);
        assert!(matches!(end, Resumed::Error(ref m) if m.starts_with("t.luau:")), "a syntax error: {end:?}");
        // a game function refusing its arguments: at the line that called it
        let s = scripts("\n\nobjective(1)");
        let thread = s.start("t").unwrap();
        assert!(matches!(s.resume(&thread, MultiValue::new()), Resumed::Call(..)));
        let refused = MultiValue::from_iter([Value::Boolean(false), Value::String(s.lua().create_string("bad text").unwrap())]);
        assert!(matches!(s.resume(&thread, refused), Resumed::Error(ref m) if m == "t.luau:3: bad text"));
    }

    fn the_sandbox() {
        let (_, end) = run(&scripts("return tostring(io) .. tostring(os) .. tostring(require)"), 2);
        assert!(matches!(end, Resumed::Ended(Some(ref l)) if l == "nilnilnil"), "{end:?}");
        let (_, end) = run(&scripts("os.exit(1)"), 2);
        assert!(matches!(end, Resumed::Error(ref m) if m.starts_with("t.luau:1:")), "{end:?}");
        // the libraries are read-only, and one run's globals don't leak into the next
        let (_, end) = run(&scripts("string.len = nil"), 2);
        assert!(matches!(end, Resumed::Error(_)), "{end:?}");
        let s = scripts("local was = leaked\nleaked = 1\nreturn tostring(was)");
        for _ in 0..2 {
            assert!(matches!(run(&s, 2).1, Resumed::Ended(Some(ref l)) if l == "nil"));
        }
        // an endless loop is stopped, not the game
        let (_, end) = run(&scripts("while true do end"), 2);
        assert!(matches!(end, Resumed::Error(ref m) if m.contains("too long")), "{end:?}");
        // only game functions yield
        let (_, end) = run(&scripts("coroutine.yield(5)"), 2);
        assert!(matches!(end, Resumed::Error(_)), "{end:?}");
    }

    fn the_first_call_names_the_phones() {
        assert_eq!(scripts("-- hi\nrings_at('pond', 'harbour')\nobjective('x')").rings("t").0, ["pond", "harbour"]);
        let both = scripts("rings_at('pond')\nrings_after('a_1_x', 'b_2_y')\nobjective('x')").rings("t");
        assert_eq!(both, (vec!["pond".to_string()], vec!["a_1_x".to_string(), "b_2_y".to_string()]));
        for none in ["objective('x')\nrings_at('pond')", "return 'x'", "objective('"] {
            assert!(scripts(none).rings("t").0.is_empty(), "{none}");
        }
    }

    fn one_script_calls_another() {
        let s = Scripts::new(vec![("t".into(), "objective('a')\nreturn script('u')(2)".into()), ("u".into(), "local n = ...\nwait_frame()\nreturn 'got ' .. n".into())]);
        let (calls, end) = run(&s, 5);
        assert_eq!(calls, ["objective", "wait_frame"]);
        assert!(matches!(end, Resumed::Ended(Some(ref l)) if l == "got 2"), "{end:?}");
        let (_, end) = run(&scripts("\nscript('moon')"), 5);
        assert!(matches!(end, Resumed::Error(ref m) if m == "t.luau:2: no script moon"), "{end:?}");
    }

    /// In one test: each test costs start-up instructions (tools/test-times.sh).
    #[test]
    fn the_runtime() {
        a_script_calls_game_functions_and_ends();
        errors_name_the_file_and_line();
        the_sandbox();
        the_first_call_names_the_phones();
        one_script_calls_another();
    }
}
