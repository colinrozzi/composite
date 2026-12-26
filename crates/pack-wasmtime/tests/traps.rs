//! A trap ends the call it happens in, wherever in the call it happens.

use packr_core::{
    call_with_value, CallError, EngineError, HostImports, TrapKind, Val, Value, WasmEngine,
    WasmInstance,
};
use packr_wasmtime::{call_resume, WasmtimeEngine};

/// Where the guest's `echo` notes that it ran.
const RAN: usize = 32 * 1024;

/// A guest whose `echo` sets the byte at [`RAN`] and answers with its input.
/// `extra` is more module text, such as an allocator.
fn guest(extra: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
            (memory (export "memory") 1)
            {extra}
            (func (export "echo") (param $in i32) (param $len i32) (param $out i32) (param $out_len i32) (result i32)
                (i32.store8 (i32.const {RAN}) (i32.const 1))
                (i32.store (local.get $out) (local.get $in))
                (i32.store (local.get $out_len) (local.get $len))
                (i32.const 0))
            (func (export "__pack_resume") (param i32 i32 i32 i32 i32) (result i32) (i32.const 0)))"#
    ))
    .expect("wat")
}

const TRAPPING_ALLOC: &str =
    r#"(func (export "__pack_alloc") (param i32) (result i32) (unreachable))"#;

fn ran(instance: &impl WasmInstance) -> bool {
    let mut byte = [0];
    instance.read_memory(RAN, &mut byte).expect("read");
    byte[0] != 0
}

fn assert_alloc_trapped(result: Result<Value, CallError>) {
    match result {
        Err(CallError::Engine(EngineError::Call { name, trap, .. })) => {
            assert_eq!(name, "__pack_alloc");
            assert_eq!(trap, Some(TrapKind::Unreachable));
        }
        other => panic!("expected a trap in __pack_alloc, got {other:?}"),
    }
}

#[tokio::test]
async fn a_trap_in_the_allocator_ends_the_call() {
    let engine = WasmtimeEngine::new();
    let module = engine.compile(&guest(TRAPPING_ALLOC)).await.unwrap();
    let mut instance = engine
        .instantiate(&module, HostImports::new())
        .await
        .unwrap();

    let result = call_with_value(&mut instance, "echo", &Value::S64(5)).await;

    assert!(
        !ran(&instance),
        "echo ran in a trapped instance: {result:?}"
    );
    assert_alloc_trapped(result);
}

#[tokio::test]
async fn a_guest_with_no_allocator_gets_the_fixed_buffer() {
    let engine = WasmtimeEngine::new();
    let module = engine.compile(&guest("")).await.unwrap();
    let mut instance = engine
        .instantiate(&module, HostImports::new())
        .await
        .unwrap();

    let result = call_with_value(&mut instance, "echo", &Value::S64(5)).await;

    assert_eq!(result.unwrap(), Value::S64(5));
    assert!(ran(&instance));
}

#[tokio::test]
async fn a_trap_in_the_allocator_ends_a_resumable_call() {
    let engine = WasmtimeEngine::new();
    let module = engine.compile(&guest(TRAPPING_ALLOC)).await.unwrap();

    let result = call_resume(&engine, &module, HostImports::new(), "echo", &Value::S64(5)).await;

    assert_alloc_trapped(result);
}

/// Call an export with the given body, one epoch past its deadline if `late`,
/// and give the error.
async fn error_of(body: &str, args: &[Val], late: bool) -> EngineError {
    let engine = WasmtimeEngine::new();
    let wasm = guest(&format!(
        r#"(table 1 funcref) (type $t (func)) (func $f (export "f") {body})"#
    ));
    let module = engine.compile(&wasm).await.unwrap();
    let mut instance = engine
        .instantiate(&module, HostImports::new())
        .await
        .unwrap();
    if late {
        instance.set_deadline(1);
        engine.engine().increment_epoch();
    }
    instance.call("f", args).await.expect_err("f fails")
}

#[tokio::test]
async fn the_error_keeps_the_kind_of_trap() {
    let cases = [
        ("unreachable", false, TrapKind::Unreachable),
        ("(loop br 0)", true, TrapKind::Deadline),
        (
            "(drop (i32.load (i32.const -4)))",
            false,
            TrapKind::MemoryOutOfBounds,
        ),
        ("(call $f)", false, TrapKind::StackOverflow),
        (
            "(drop (i32.div_u (i32.const 1) (i32.const 0)))",
            false,
            TrapKind::DivisionByZero,
        ),
    ];
    for (body, late, expected) in cases {
        let error = error_of(body, &[], late).await;
        // The message says it too.
        let message = error.to_string();
        assert!(
            message.starts_with(&format!("call to 'f' failed ({expected}): ")),
            "{message}"
        );
        match error {
            EngineError::Call { trap, .. } => assert_eq!(trap, Some(expected), "{body}"),
            other => panic!("{body}: {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_trap_with_no_kind_of_its_own_is_other() {
    let error = error_of("(call_indirect (type $t) (i32.const 0))", &[], false).await;
    assert!(
        matches!(
            error,
            EngineError::Call {
                trap: Some(TrapKind::Other(_)),
                ..
            }
        ),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_call_the_engine_refuses_is_not_a_trap() {
    let error = error_of("", &[Val::I32(1)], false).await;
    assert!(
        matches!(error, EngineError::Call { trap: None, .. }),
        "{error:?}"
    );
}
