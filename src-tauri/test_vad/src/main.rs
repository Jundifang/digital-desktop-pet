use std::path::Path;
use onnxruntime::{environment::EnvBuilder, LoggingLevel, GraphOptimizationLevel};

fn main() {
    env_logger::init();
    println!("=== Silero VAD 测试程序 ===\n");
    
    let model_path = Path::new("../models/silero_vad.onnx");
    let dll_path = Path::new("onnxruntime.dll");
    
    println!("检查模型文件: {:?}", model_path);
    if model_path.exists() {
        println!("✅ 模型文件存在");
    } else {
        println!("❌ 模型文件不存在");
        return;
    }
    
    println!("\n检查 ONNX Runtime DLL: {:?}", dll_path);
    if dll_path.exists() {
        println!("✅ onnxruntime.dll 存在");
    } else {
        println!("❌ onnxruntime.dll 不存在");
        return;
    }
    
    println!("\n尝试加载 ONNX Runtime...");
    
    match EnvBuilder::new()
        .with_name("vad_test")
        .with_log_level(LoggingLevel::Warning)
        .build() 
    {
        Ok(env) => {
            println!("✅ ONNX Runtime 加载成功");
            
            println!("\n尝试加载 VAD 模型...");
            match env.new_session_builder()
                .and_then(|builder: onnxruntime::session::SessionBuilder| builder
                    .with_optimization_level(GraphOptimizationLevel::Basic)
                    .and_then(|builder: onnxruntime::session::SessionBuilder| builder.with_model_from_file(&model_path))
                )
            {
                Ok(session) => {
                    println!("✅ VAD 模型加载成功");
                    println!("   输入数量: {}", session.inputs().len());
                    println!("   输出数量: {}", session.outputs().len());
                    
                    println!("\n模型输入:");
                    for input in session.inputs() {
                        println!("   - {}: {:?}", input.name(), input.dimensions());
                    }
                    
                    println!("\n模型输出:");
                    for output in session.outputs() {
                        println!("   - {}: {:?}", output.name(), output.dimensions());
                    }
                    
                    println!("\n✅ VAD 模型测试成功！可以正常使用");
                }
                Err(e) => {
                    println!("❌ VAD 模型加载失败");
                    println!("   错误: {}", e);
                }
            }
        }
        Err(e) => {
            println!("❌ ONNX Runtime 加载失败");
            println!("   错误: {}", e);
            println!("\n请确保 onnxruntime.dll 在系统 PATH 中");
        }
    }
    
    println!("\n=== 测试完成 ===");
}
