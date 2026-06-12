use desktop_pet::ollama_stream::{create_ollama, Message};
use tokio::sync::mpsc;
use desktop_pet::LlmEvent;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    println!("测试 Ollama Chat API 功能");
    println!("========================");
    
    // 创建 Ollama 客户端
    let ollama = create_ollama(None);
    
    // 测试 1: 基本聊天功能
    println!("\n测试 1: 基本聊天功能");
    println!("------------------------");
    
    let messages = vec![
        Message {
            role: "user".to_string(),
            content: "你好，你是谁？".to_string(),
        },
    ];
    
    let (tx, mut rx) = mpsc::channel(10);
    let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    
    let ollama_clone = ollama.clone();
    tokio::spawn(async move {
        match ollama_clone.chat(&messages, Some("你是一个智能助手，回答要简洁友好。"), tx, cancel_flag).await {
            Ok(_) => println!("聊天请求成功完成"),
            Err(e) => println!("聊天请求失败: {}", e),
        }
    });
    
    println!("等待响应...");
    let mut full_response = String::new();
    while let Some(event) = rx.recv().await {
        match event {
            LlmEvent::Token(token) => {
                print!("{}", token);
                full_response.push_str(&token);
            }
            LlmEvent::Reasoning(reasoning) => {
                println!("\n[思考]: {}", reasoning);
            }
            LlmEvent::GenerationEnd(_) => {
                println!("\n[生成完成]");
                break;
            }
            LlmEvent::Error(error) => {
                println!("\n[错误]: {}", error);
                break;
            }
        }
    }
    
    // 测试 2: 多轮对话
    println!("\n\n测试 2: 多轮对话");
    println!("------------------------");
    
    let messages2 = vec![
        Message {
            role: "user".to_string(),
            content: "你好，你是谁？".to_string(),
        },
        Message {
            role: "assistant".to_string(),
            content: full_response,
        },
        Message {
            role: "user".to_string(),
            content: "你能做什么？".to_string(),
        },
    ];
    
    let (tx2, mut rx2) = mpsc::channel(10);
    let cancel_flag2 = Arc::new(std::sync::atomic::AtomicBool::new(false));
    
    let ollama_clone2 = ollama.clone();
    tokio::spawn(async move {
        match ollama_clone2.chat(&messages2, Some("你是一个智能助手，回答要简洁友好。"), tx2, cancel_flag2).await {
            Ok(_) => println!("多轮聊天请求成功完成"),
            Err(e) => println!("多轮聊天请求失败: {}", e),
        }
    });
    
    println!("等待响应...");
    while let Some(event) = rx2.recv().await {
        match event {
            LlmEvent::Token(token) => {
                print!("{}", token);
            }
            LlmEvent::Reasoning(reasoning) => {
                println!("\n[思考]: {}", reasoning);
            }
            LlmEvent::GenerationEnd(_) => {
                println!("\n[生成完成]");
                break;
            }
            LlmEvent::Error(error) => {
                println!("\n[错误]: {}", error);
                break;
            }
        }
    }
    
    // 测试 3: 同步聊天
    println!("\n\n测试 3: 同步聊天");
    println!("------------------------");
    
    let messages3 = vec![
        Message {
            role: "user".to_string(),
            content: "1+1等于多少？".to_string(),
        },
    ];
    
    match ollama.chat_sync(&messages3, Some("你是一个数学助手，只回答数字结果。")).await {
        Ok(response) => println!("同步聊天响应: {}", response),
        Err(e) => println!("同步聊天失败: {}", e),
    }
    
    println!("\n所有测试完成！");
}