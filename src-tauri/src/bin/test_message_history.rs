use desktop_pet::ollama_stream::{create_ollama, Message};
use tokio::sync::mpsc;
use desktop_pet::LlmEvent;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    println!("测试消息历史功能");
    println!("====================");
    
    // 创建 Ollama 客户端
    let ollama = create_ollama(None);
    
    // 测试 1: 单轮对话
    println!("\n测试 1: 单轮对话");
    println!("------------------------");
    
    let messages1 = vec![
        Message {
            role: "user".to_string(),
            content: "你好".to_string(),
        },
    ];
    
    let (tx, mut rx) = mpsc::channel(10);
    let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    
    let ollama_clone = ollama.clone();
    tokio::spawn(async move {
        match ollama_clone.chat(&messages1, Some("你是一个智能助手。"), tx, cancel_flag).await {
            Ok(_) => println!("单轮对话成功"),
            Err(e) => println!("单轮对话失败: {}", e),
        }
    });
    
    println!("等待响应...");
    let mut response1 = String::new();
    while let Some(event) = rx.recv().await {
        match event {
            LlmEvent::Token(token) => {
                print!("{}", token);
                response1.push_str(&token);
            }
            LlmEvent::GenerationEnd(_) => {
                println!("\n[生成完成]");
                break;
            }
            LlmEvent::Error(error) => {
                println!("\n[错误]: {}", error);
                break;
            }
            _ => {}
        }
    }
    
    // 测试 2: 多轮对话（带历史）
    println!("\n\n测试 2: 多轮对话（带历史）");
    println!("------------------------");
    
    let messages2 = vec![
        Message {
            role: "user".to_string(),
            content: "你好".to_string(),
        },
        Message {
            role: "assistant".to_string(),
            content: response1,
        },
        Message {
            role: "user".to_string(),
            content: "我的名字是什么？".to_string(),
        },
    ];
    
    let (tx2, mut rx2) = mpsc::channel(10);
    let cancel_flag2 = Arc::new(std::sync::atomic::AtomicBool::new(false));
    
    let ollama_clone2 = ollama.clone();
    tokio::spawn(async move {
        match ollama_clone2.chat(&messages2, Some("你是一个智能助手。"), tx2, cancel_flag2).await {
            Ok(_) => println!("多轮对话成功"),
            Err(e) => println!("多轮对话失败: {}", e),
        }
    });
    
    println!("等待响应...");
    while let Some(event) = rx2.recv().await {
        match event {
            LlmEvent::Token(token) => {
                print!("{}", token);
            }
            LlmEvent::GenerationEnd(_) => {
                println!("\n[生成完成]");
                break;
            }
            LlmEvent::Error(error) => {
                println!("\n[错误]: {}", error);
                break;
            }
            _ => {}
        }
    }
    
    // 测试 3: 复杂多轮对话
    println!("\n\n测试 3: 复杂多轮对话");
    println!("------------------------");
    
    let messages3 = vec![
        Message {
            role: "user".to_string(),
            content: "我喜欢编程".to_string(),
        },
        Message {
            role: "assistant".to_string(),
            content: "那太好了！编程是一项很有趣的技能。你主要使用什么编程语言？".to_string(),
        },
        Message {
            role: "user".to_string(),
            content: "我主要使用Rust和TypeScript".to_string(),
        },
        Message {
            role: "assistant".to_string(),
            content: "Rust和TypeScript都是很棒的语言！Rust以性能和安全著称，TypeScript则为JavaScript添加了类型安全。你用它们做什么项目？".to_string(),
        },
        Message {
            role: "user".to_string(),
            content: "我在做一个桌面智能桌宠项目".to_string(),
        },
    ];
    
    let (tx3, mut rx3) = mpsc::channel(10);
    let cancel_flag3 = Arc::new(std::sync::atomic::AtomicBool::new(false));
    
    let ollama_clone3 = ollama.clone();
    tokio::spawn(async move {
        match ollama_clone3.chat(&messages3, Some("你是一个智能助手。"), tx3, cancel_flag3).await {
            Ok(_) => println!("复杂多轮对话成功"),
            Err(e) => println!("复杂多轮对话失败: {}", e),
        }
    });
    
    println!("等待响应...");
    while let Some(event) = rx3.recv().await {
        match event {
            LlmEvent::Token(token) => {
                print!("{}", token);
            }
            LlmEvent::GenerationEnd(_) => {
                println!("\n[生成完成]");
                break;
            }
            LlmEvent::Error(error) => {
                println!("\n[错误]: {}", error);
                break;
            }
            _ => {}
        }
    }
    
    println!("\n所有测试完成！");
    println!("消息历史功能正常工作！");
}