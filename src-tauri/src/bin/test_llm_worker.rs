use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use desktop_pet::{create_ollama, check_ollama_health, OllamaConfig, LlmEvent};
use std::sync::Arc;

fn main() {
    println!("=== LLM Worker 测试程序 ===\n");
    
    let rt = Runtime::new().expect("创建 Tokio 运行时失败");
    
    rt.block_on(async {
        let config = OllamaConfig::default();
        
        println!("检查 Ollama 服务状态...");
        
        // 检查 Ollama 健康状态
        let is_healthy = check_ollama_health(&config.endpoint).await;
        
        if !is_healthy {
            println!("❌ Ollama 服务未运行");
            println!("   请确保 Ollama 已安装并正在运行");
            println!("   安装指南: https://ollama.com/download");
            return;
        }
        
        println!("✅ Ollama 服务运行正常");
        
        println!("\n尝试启动 LLM Worker...");
        
        let ollama = create_ollama(Some(config));
        
        println!("✅ LLM Worker 启动成功");
        println!("   配置: 端点={}, 模型={}", 
            ollama.config.endpoint, 
            ollama.config.model);
        
        println!("\n测试文本生成...");
        println!("提示: '你好，请介绍一下自己'");
        
        // 创建通道接收 LLM 事件
        let (tx, mut rx) = mpsc::channel::<LlmEvent>(100);
        let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        
        // 启动生成任务
        let prompt = "你好，请介绍一下自己".to_string();
        let ollama_clone = ollama.clone();
        let cancel_flag_clone = cancel_flag.clone();
        
        let generate_task = tokio::spawn(async move {
            if let Err(e) = ollama_clone.generate(&prompt, tx, cancel_flag_clone).await {
                eprintln!("生成失败: {}", e);
            }
        });
        
        // 接收并显示结果
        let mut full_response = String::new();
        let mut token_count = 0;
        
        while let Some(event) = rx.recv().await {
            match event {
                LlmEvent::Token(token) => {
                    print!("{}", token);
                    full_response.push_str(&token);
                    token_count += 1;
                }
                LlmEvent::Reasoning(_reasoning) => {
                    // 思考过程不显示在测试输出中
                }
                LlmEvent::GenerationEnd(_) => {
                    println!("\n\n✅ 生成完成");
                    println!("   总 token 数: {}", token_count);
                    println!("   响应长度: {} 字符", full_response.len());
                    break;
                }
                LlmEvent::Error(e) => {
                    println!("\n❌ 生成错误: {}", e);
                    break;
                }
            }
        }
        
        // 等待生成任务完成
        let _ = generate_task.await;
        
        println!("\n测试完成，正在关闭 LLM Worker...");
    });
    
    println!("\n=== 测试完成 ===");
}
