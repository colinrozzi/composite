//! A link wires the import of the consumer it names (ticket t-034d90b55312).
//!
//! Two components may import the same function and be linked to different
//! providers. After the merge both imports had the same `(module, name)`, and
//! compose took the first one still unwired, whatever consumer the link named:
//! unless the links came in component order, a shim built for one component's
//! memory was attached to the other's import, and the providers were swapped.
//!
//! Here `top` (the entry) and `mid` both import `math.double`; top's is linked to
//! `x2` and mid's to `x3`. `run(7)` is `double(7) * 1000 + mid(7)`: 14021.

use packr::compose::{compose, Component, GraphLink};
use wasmtime::{Config, Engine, Linker, Module, Store};

const DOUBLE: &str =
    r#"(import "math" "double" (func $double (param i32 i32 i32 i32) (result i32)))"#;
const MID: &str = r#"(import "mid" "mid" (func $mid (param i32 i32 i32 i32) (result i32)))"#;

/// A component with the exports compose needs, whose allocator starts at `heap`
/// (a different address in each component, so a shim using the wrong memory
/// can't read the right bytes by luck). `$answer` returns an i64 through the
/// result slots; `$ask_<f>` calls the import `$f` with an i64 and reads its i64.
fn component(
    name: &str,
    entry: bool,
    heap: u32,
    imports: &[(&str, &str)],
    body: &str,
) -> Component {
    let decls: String = imports.iter().map(|(_, decl)| *decl).collect();
    let asks: String = imports
        .iter()
        .map(|(f, _)| {
            format!(
                r#"(func $ask_{f} (param $n i64) (result i64) (local $p i32)
    (local.set $p (call $alloc (i32.const 16)))
    (i64.store (local.get $p) (local.get $n))
    (if (i32.lt_s (call ${f} (local.get $p) (i32.const 8)
          (i32.add (local.get $p) (i32.const 8)) (i32.add (local.get $p) (i32.const 12))) (i32.const 0))
      (then unreachable))
    (i64.load (i32.load offset=8 (local.get $p))))"#
            )
        })
        .collect();
    let wat = format!(
        r#"(module {decls}
  (memory (export "memory") 1)
  (global $bump (mut i32) (i32.const {heap}))
  (func $alloc (export "__pack_alloc") (param $n i32) (result i32) (local $p i32)
    (local.set $p (global.get $bump))
    (global.set $bump (i32.and (i32.add (i32.add (global.get $bump) (local.get $n)) (i32.const 7)) (i32.const -8)))
    (local.get $p))
  (func (export "__pack_free") (param i32 i32))
  (func $answer (param $v i64) (param $out i32) (param $len i32) (result i32) (local $p i32)
    (local.set $p (call $alloc (i32.const 8)))
    (i64.store (local.get $p) (local.get $v))
    (i32.store (local.get $out) (local.get $p))
    (i32.store (local.get $len) (i32.const 8))
    (i32.const 0))
  {asks}
  {body})"#
    );
    Component {
        name: name.into(),
        wasm: wat::parse_str(&wat).unwrap(),
        entry,
    }
}

/// A provider of `double` that multiplies by `factor`.
fn times(name: &str, heap: u32, factor: i64) -> Component {
    let body = format!(
        r#"(func (export "double") (param i32 i32 i32 i32) (result i32)
    (call $answer (i64.mul (i64.load (local.get 0)) (i64.const {factor}))
      (local.get 2) (local.get 3)))"#
    );
    component(name, false, heap, &[], &body)
}

fn top() -> Component {
    component(
        "top",
        true,
        4096,
        &[("double", DOUBLE), ("mid", MID)],
        r#"(func (export "run") (param i64) (result i64)
    (i64.add (i64.mul (call $ask_double (local.get 0)) (i64.const 1000))
             (call $ask_mid (local.get 0))))"#,
    )
}

fn mid() -> Component {
    component(
        "mid",
        false,
        12288,
        &[("double", DOUBLE)],
        r#"(func (export "mid") (param i32 i32 i32 i32) (result i32)
    (call $answer (call $ask_double (i64.load (local.get 0))) (local.get 2) (local.get 3)))"#,
    )
}

fn link(consumer: &str, import: (&str, &str), provider: &str) -> GraphLink {
    GraphLink {
        consumer: consumer.into(),
        import_module: import.0.into(),
        import_name: import.1.into(),
        provider: provider.into(),
        export_name: import.1.into(),
    }
}

/// `run(7)` in the composite; `host_factor` is what a host `math.double`
/// multiplies by, when the composite is to have one.
fn run(composite: &[u8], host_factor: Option<i64>) -> i64 {
    let engine = Engine::new(Config::new().wasm_multi_memory(true)).unwrap();
    let module = Module::new(&engine, composite).unwrap();
    let mut linker = Linker::new(&engine);
    if let Some(factor) = host_factor {
        linker
            .func_wrap(
                "math",
                "double",
                move |mut c: wasmtime::Caller<'_, ()>,
                      p: i32,
                      _l: i32,
                      out: i32,
                      len: i32|
                      -> i32 {
                    let memory = c.get_export("memory").unwrap().into_memory().unwrap();
                    let alloc = c.get_export("__pack_alloc").unwrap().into_func().unwrap();
                    let alloc = alloc.typed::<i32, i32>(&c).unwrap();
                    let mut n = [0; 8];
                    memory.read(&c, p as usize, &mut n).unwrap();
                    let at = alloc.call(&mut c, 8).unwrap();
                    let answer = i64::from_le_bytes(n) * factor;
                    for (to, bytes) in [
                        (at, &answer.to_le_bytes()[..]),
                        (out, &at.to_le_bytes()[..]),
                        (len, &8i32.to_le_bytes()[..]),
                    ] {
                        memory.write(&mut c, to as usize, bytes).unwrap();
                    }
                    0
                },
            )
            .unwrap();
    }
    let mut store = Store::new(&engine, ());
    let instance = linker.instantiate(&mut store, &module).unwrap();
    instance
        .get_typed_func::<i64, i64>(&mut store, "run")
        .unwrap()
        .call(&mut store, 7)
        .unwrap()
}

/// Whatever order the links and the components come in, each consumer reaches
/// the provider its own link names.
#[test]
fn two_consumers_of_one_import_each_reach_their_own_provider_in_any_link_order() {
    let links = [
        link("top", ("math", "double"), "x2"),
        link("mid", ("math", "double"), "x3"),
        link("top", ("mid", "mid"), "mid"),
    ];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let links: Vec<GraphLink> = order.iter().map(|&i| links[i].clone()).collect();
        for entry_last in [false, true] {
            let mut components = vec![top(), mid(), times("x2", 20480, 2), times("x3", 28672, 3)];
            if entry_last {
                components.reverse();
            }
            let composite = compose(components, &links).expect("compose");
            assert_eq!(
                run(&composite, None),
                14021,
                "link order {order:?}, entry last: {entry_last}"
            );
        }
    }
}

/// A link for one component leaves another's unlinked import of the same
/// function to the host, whichever of the two is the entry.
#[test]
fn a_link_leaves_another_components_unlinked_import_to_the_host() {
    let mid_link = link("top", ("mid", "mid"), "mid");
    // (the linked consumer, run(7) with x2 for it and a host that multiplies by 5)
    for (consumer, expected) in [("top", 14035), ("mid", 35014)] {
        let links = [link(consumer, ("math", "double"), "x2"), mid_link.clone()];
        let composite =
            compose(vec![top(), mid(), times("x2", 20480, 2)], &links).expect("compose");
        assert_eq!(run(&composite, Some(5)), expected, "linked: {consumer}");
    }
}

/// A second link for an import that is already wired is refused; it never falls
/// through to another component's import of the same function.
#[test]
fn a_second_link_for_one_import_is_refused() {
    let links = [
        link("top", ("math", "double"), "x2"),
        link("top", ("math", "double"), "x3"),
        link("mid", ("math", "double"), "x3"),
        link("top", ("mid", "mid"), "mid"),
    ];
    let components = vec![top(), mid(), times("x2", 20480, 2), times("x3", 28672, 3)];
    let err = compose(components, &links).expect_err("two links for one import");
    let err = format!("{err:#}");
    assert!(
        err.contains("math.double") && err.contains("`top`"),
        "{err}"
    );
}
