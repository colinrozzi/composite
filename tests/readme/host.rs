use packr::{abi::Value, Runtime};

pub fn call_run(wasm: &[u8]) -> Result<Value, Box<dyn std::error::Error>> {
    let runtime = Runtime::new();
    let module = runtime.load_module(wasm)?;
    let mut instance = module.instantiate()?;
    // run(20) = double(20) + 1 = 41
    Ok(instance.call_with_value("run", &Value::S64(20))?)
}
