use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use desktop_pet::{test_piper_connection, list_available_voices, PiperConfig, create_piper_worker};

fn main() {
    println!("=== TTS Worker 测试程序 ===\n");
    
    let rt = Runtime::new().expect("创建 Tokio 运行时失败");
    
    rt.block_on(async {
        println!("检查 Piper 服务状态...");
        
        // 检查 Piper 是否可用
        match test_piper_connection("").await {
            Ok(true) => {
                println!("✅ Piper 服务可用");
            }
            Ok(false) => {
                println!("❌ Piper 服务未运行或不可用");
                println!("   请确保 Piper 已正确安装");
                return;
            }
            Err(e) => {
                println!("❌ 检查 Piper 服务失败: {}", e);
                return;
            }
        }
        
        println!("\n列出可用语音...");
        
        // 列出可用语音
        let voices = list_available_voices();
        if voices.is_empty() {
            println!("ℹ️ 未找到可用语音模型文件");
            println!("   请将 .onnx 语音模型文件放入 voices/ 目录");
        } else {
            println!("✅ 找到 {} 个可用语音:", voices.len());
            for (i, voice) in voices.iter().enumerate() {
                println!("   {}. {}", i + 1, voice);
            }
        }
        
        // 获取项目根目录
        let mut project_root = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
        project_root.pop(); // 移除可执行文件名
        project_root.pop(); // 移除 debug/release 目录
        project_root.pop(); // 移除 target 目录
        project_root.pop(); // 移除 src-tauri 目录
        
        // 构建默认语音模型路径
        let mut model_path = project_root.clone();
        model_path.push("voices");
        model_path.push("model.onnx");
        
        let model_path_str = model_path.to_str().unwrap_or("voices/model.onnx");
        
        // 检查模型文件是否存在
        if !model_path.exists() {
            println!("\n❌ 语音模型文件不存在: {}", model_path_str);
            println!("   跳过 TTS Worker 功能测试");
            println!("\n✅ TTS 模块基础测试通过（Piper 可用，但缺少语音模型）");
            return;
        }
        
        println!("\n尝试启动 TTS Worker...");
        
        let config = PiperConfig {
            model_path: model_path_str.to_string(),
            sample_rate: 22050,
            speed: 1.0,
            speaker_id: 0,
        };
        
        let mut worker = create_piper_worker(Some(config));
        
        println!("✅ TTS Worker 创建成功");
        println!("   配置: 模型={}, 采样率={}Hz, 语速={:.1}, 说话人ID={}", 
            worker.get_config().model_path,
            worker.get_config().sample_rate,
            worker.get_config().speed,
            worker.get_config().speaker_id);
        
        println!("\n测试语音合成...");
        println!("文本: '你好，这是一个测试'");
        
        // 启动 worker
        if let Err(e) = worker.start() {
            println!("❌ 启动 TTS Worker 失败: {}", e);
            return;
        }
        
        println!("✅ TTS Worker 启动成功");
        
        // 创建通道接收 TTS 事件
        let (tx, _rx) = mpsc::channel(100);
        
        // 发送文本进行合成
        match worker.speak("你好，这是一个测试", tx) {
            Ok(_) => {
                println!("✅ 文本已发送到 TTS Worker");
            }
            Err(e) => {
                println!("❌ 发送文本失败: {}", e);
            }
        }
        
        // 等待一段时间让合成完成
        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
        
        println!("\n测试完成，正在关闭 TTS Worker...");
        
        // 停止 worker
        worker.stop();
        
        println!("✅ TTS Worker 已关闭");
    });
    
    println!("\n=== 测试完成 ===");
}
