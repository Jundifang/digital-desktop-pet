import { useState, useRef, useEffect, useCallback } from 'react';
import { emit, listen } from '@tauri-apps/api/event';
import { VoiceInput } from '../components/VoiceInput/VoiceInput';
import { ChatGPTWaveform } from '../components/ChatGPTWaveform/ChatGPTWaveform.tsx';
import { ChatMessage } from '../components/ChatMessage/ChatMessage';
import {
  chatService,
  type ChatMessage as ChatMessageType,
  type MessageRole,
} from '../services/chatService';
import { chatHistoryService, type ChatHistory } from '../services/chatHistoryService';
import './ChatPage.css';

/**
 * 生成唯一ID
 */
function generateId(): string {
  return `${Date.now()}-${Math.random().toString(36).substring(2, 9)}`;
}

/**
 * 聊天窗口页面
 * 作为独立的 Tauri 窗口运行
 * 渲染完成后通知窗口管理器显示窗口
 */
export default function ChatPage() {
  // 当前对话ID
  const [currentChatId, setCurrentChatId] = useState<string | null>(null);
  // 消息列表
  const [messages, setMessages] = useState<ChatMessageType[]>([
    {
      id: generateId(),
      role: 'assistant',
      content: '你好呀！',
      timestamp: new Date(),
    },
  ]);
  // 输入内容
  const [inputValue, setInputValue] = useState('');
  // 是否正在等待响应
  const [isLoading, setIsLoading] = useState(false);
  // 消息区域引用
  const messagesEndRef = useRef<HTMLDivElement>(null);
  // 输入框引用
  const inputRef = useRef<HTMLTextAreaElement>(null);
  // 是否已通知窗口管理器
  const hasNotifiedRef = useRef(false);
  // 存储 sendMessageToLLM 的最新引用
  const sendMessageToLLMRef = useRef<typeof sendMessageToLLM>();
  // 语音输入状态（预留，用于后续UI状态展示）
  const [, setVoiceStatus] = useState<'idle' | 'recording' | 'finalizing' | 'error'>('idle');
  // 当前正在流式接收的消息ID
  const streamingMessageIdRef = useRef<string | null>(null);
  // 思考开始时间
  const thinkingStartTimeRef = useRef<Date | null>(null);
  // 重试计数器
  const retryCountRef = useRef(0);
  const MAX_RETRIES = 3;
  // 用户是否手动滚动过
  const userHasScrolledRef = useRef(false);
  // 消息容器引用
  const messagesContainerRef = useRef<HTMLDivElement>(null);
  // 编辑状态
  const [editingMessage, setEditingMessage] = useState<{
    content: string;
    index: number;
    originalMessage: ChatMessageType;
  } | null>(null);
  // 音量状态
  const [volumeData, setVolumeData] = useState<Uint8Array | null>(null);
  // 录音状态
  const [isRecording, setIsRecording] = useState(false);
  // 语音临时转录结果长度（用于用户输入保护）
  const sttSegmentLengthRef = useRef(0);

  /**
   * 自动滚动到底部
   */
  const scrollToBottom = useCallback(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, []);

  /**
   * 页面加载完成后通知窗口管理器
   */
  useEffect(() => {
    if (hasNotifiedRef.current) return;
    hasNotifiedRef.current = true;

    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        emit('chat-page-ready');
      });
    });
  }, []);

  // 消息变化时自动滚动（仅当用户没有手动滚动过或正在流式接收时）
  useEffect(() => {
    // 如果用户正在手动滚动，不自动滚动
    if (userHasScrolledRef.current) return;
    
    // 如果正在流式接收，滚动到底部
    if (isLoading) {
      scrollToBottom();
    }
  }, [messages, scrollToBottom, isLoading]);
  
  // 处理用户滚动事件
  const handleScroll = useCallback(() => {
    if (!messagesContainerRef.current) return;
    
    const container = messagesContainerRef.current;
    const { scrollTop, scrollHeight, clientHeight } = container;
    
    // 检查是否接近底部（距离底部小于50px）
    const isNearBottom = scrollHeight - scrollTop - clientHeight < 50;
    
    if (isNearBottom) {
      userHasScrolledRef.current = false;
    } else {
      userHasScrolledRef.current = true;
    }
  }, []);

  // 初始化对话历史
  useEffect(() => {
    // 创建新对话
    const newChat = chatHistoryService.createHistory();
    setCurrentChatId(newChat.id);
  }, []);

  // 保存对话历史
  useEffect(() => {
    if (currentChatId && messages.length > 0) {
      // 生成标题
      const title = chatHistoryService.generateTitle(messages);
      chatHistoryService.updateTitle(currentChatId, title);
      
      // 保存消息
      chatHistoryService.updateMessages(currentChatId, messages);
    }
  }, [currentChatId, messages]);

  // 组件卸载时清理
  useEffect(() => {
    return () => {
      chatService.destroy();
    };
  }, []);

  /**
   * 处理流式响应数据
   * @param content 内容增量
   * @param reasoning 思考过程增量
   * @param reasoningDuration 思考时长（毫秒）
   * @param done 是否完成
   * @param error 错误信息
   */
  const handleStreamChunk = useCallback(
    (content: string = '', reasoning: string = '', reasoningDuration?: number, done: boolean = false, error?: string) => {
      // 添加调试日志
      if (reasoning) {
        console.log('[ChatPage] 收到思考过程:', reasoning);
      }
      if (reasoningDuration) {
        console.log('[ChatPage] 收到思考时长:', reasoningDuration);
      }
      
      // 当收到第一个内容块时，停止显示加载指示器
      if ((content || reasoning) && isLoading) {
        setIsLoading(false);
      }
      
      // 计算思考时长
      let calculatedDuration: number | undefined = undefined;
      if (reasoning && !thinkingStartTimeRef.current) {
        // 开始思考，记录开始时间
        thinkingStartTimeRef.current = new Date();
      }
      if (content && thinkingStartTimeRef.current) {
        // 思考结束，计算时长（毫秒）
        calculatedDuration = new Date().getTime() - thinkingStartTimeRef.current.getTime();
      }
      if (done) {
        // 重置思考开始时间
        thinkingStartTimeRef.current = null;
      }
      
      setMessages(prev => {
        const lastMessage = prev[prev.length - 1];

        // 如果没有流式消息ID，创建新的AI消息
        if (!streamingMessageIdRef.current || !lastMessage || lastMessage.role !== 'assistant') {
          const newMessageId = generateId();
          streamingMessageIdRef.current = newMessageId;

          return [
            ...prev,
            {
              id: newMessageId,
              role: 'assistant',
              content: content,
              reasoning: reasoning || undefined,
              reasoningDuration: calculatedDuration,
              timestamp: new Date(),
              isStreaming: !done,
              error: error,
            },
          ];
        }

        // 更新现有消息
        return prev.map((msg, index) => {
          if (index === prev.length - 1 && msg.role === 'assistant') {
            return {
              ...msg,
              content: content ? msg.content + content : msg.content,
              reasoning: reasoning ? (msg.reasoning || '') + reasoning : msg.reasoning,
              reasoningDuration: calculatedDuration || msg.reasoningDuration,
              isStreaming: !done,
              error: error || msg.error,
            };
          }
          return msg;
        });
      });

      if (done) {
        streamingMessageIdRef.current = null;
        setIsLoading(false);
        retryCountRef.current = 0;
      }
    },
    [isLoading]
  );

  /**
   * 发送消息到LLM
   * @param retryMessageId 可选的重试消息ID（编辑模式下使用）
   * @param messagesToSend 可选的消息列表（用于确保发送最新的消息）
   */
  const sendMessageToLLM = useCallback(
    async (retryMessageId?: string, messagesToSend?: ChatMessageType[]) => {
      if (isLoading && !retryMessageId) return;

      setIsLoading(true);

      // 准备历史消息上下文（使用传入的消息列表或当前状态）
      const messagesToUse = messagesToSend || messages;
      const historyMessages = messagesToUse
        .filter(m => !m.error && !m.isStreaming)
        .map(m => ({
          role: m.role as MessageRole,
          content: m.content,
        }));

      // 如果是重试或编辑模式，清除流式消息ID以确保创建新消息
      if (retryMessageId) {
        streamingMessageIdRef.current = null;
      }

      // 发送流式请求
      await chatService.sendMessageStream(
        historyMessages,
        (chunk) => {
          handleStreamChunk(
            chunk.content,
            chunk.reasoning,
            chunk.reasoningDuration,
            chunk.done,
            chunk.error
          );
        },
        {
          temperature: 0.7,
          maxTokens: 2048,
          stream: true,
        }
      );
    },
    [messages, isLoading, handleStreamChunk]
  );

  // 保持 sendMessageToLLM 的最新引用
  useEffect(() => {
    sendMessageToLLMRef.current = sendMessageToLLM;
  }, [sendMessageToLLM]);

  /**
   * 监听预填充消息事件
   * 收到事件后直接发送消息，不填充输入框
   * 使用 cancellation 模式避免 React StrictMode 下重复执行导致监听器丢失
   */
  useEffect(() => {
    console.log('[ChatPage] registering prefill listener...');

    let cancelled = false;
    let unlisten: (() => void) | null = null;
    let isProcessingRef = false;
    let lastProcessedMessage: string = '';
    let lastProcessedTime: number = 0;

    const setupListener = async () => {
      unlisten = await listen<{ message: string; autoSend: true }>(
        'chat-prefill-message',
        (event) => {
          if (cancelled) return;

          console.log('[ChatPage] chat-prefill-message received, processing:', isProcessingRef);

          if (isProcessingRef) {
            console.log('[ChatPage] 忽略重复事件（正在处理中）');
            return;
          }

          const { message } = event.payload;
          if (!message || !message.trim()) {
            console.log('[ChatPage] 忽略空消息');
            return;
          }

          const now = Date.now();
          const trimmedMessage = message.trim();
          if (trimmedMessage === lastProcessedMessage && now - lastProcessedTime < 2000) {
            console.log('[ChatPage] 忽略重复消息（2秒内相同消息）:', trimmedMessage);
            return;
          }

          isProcessingRef = true;
          lastProcessedMessage = trimmedMessage;
          lastProcessedTime = now;

          console.log('[ChatPage] ✅ 处理预填充消息:', trimmedMessage);

          // 清除编辑状态
          setEditingMessage(null);

          // 添加用户消息
          const userMessage: ChatMessageType = {
            id: generateId(),
            role: 'user',
            content: trimmedMessage,
            timestamp: new Date(),
          };

          setMessages(prev => {
            const newMessages = [...prev, userMessage];
            // 发送到LLM（使用 ref 的最新引用）
            if (sendMessageToLLMRef.current) {
              sendMessageToLLMRef.current(undefined, newMessages);
            }
            return newMessages;
          });

          // 重置处理标志（2秒后允许再次处理）
          setTimeout(() => {
            isProcessingRef = false;
          }, 2000);
        }
      );
    };

    setupListener();

    return () => {
      cancelled = true;
      if (unlisten) {
        unlisten();
        console.log('[ChatPage] prefill listener unregistered (cleanup)');
      }
    };
  }, []);

  /**
   * 发送消息
   */
  const sendMessage = useCallback(() => {
    const trimmedInput = inputValue.trim();
    if (!trimmedInput || isLoading) return;

    if (editingMessage) {
      // 编辑模式：更新原有消息并清除后续响应
      setMessages(prev => {
        const newMessages = [...prev];
        // 更新被编辑的消息
        newMessages[editingMessage.index] = {
          ...editingMessage.originalMessage,
          content: trimmedInput,
          timestamp: new Date(),
        };
        // 清除该消息之后的所有消息（包括AI响应）
        return newMessages.slice(0, editingMessage.index + 1);
      });
      
      // 清除编辑状态
      setEditingMessage(null);
      setInputValue('');
      
      // 如果编辑的是用户消息，重新发送到LLM
      if (editingMessage.originalMessage.role === 'user') {
        setTimeout(() => {
          sendMessageToLLM(editingMessage.originalMessage.id);
        }, 100);
      }
    } else {
      // 正常模式：添加新消息
      const userMessage: ChatMessageType = {
        id: generateId(),
        role: 'user',
        content: trimmedInput,
        timestamp: new Date(),
      };

      const newMessages = [...messages, userMessage];
      setMessages(newMessages);
      setInputValue('');

      // 发送到LLM（直接传入最新的消息列表）
      sendMessageToLLM(undefined, newMessages);
    }
  }, [inputValue, isLoading, editingMessage, sendMessageToLLM]);

  /**
   * 重试发送消息
   * @param messageId 要重试的消息ID
   */
  const handleRetry = useCallback(
    (messageId: string) => {
      if (retryCountRef.current >= MAX_RETRIES) {
        alert('已达到最大重试次数，请稍后重试');
        return;
      }
      retryCountRef.current += 1;
      sendMessageToLLM(messageId);
    },
    [sendMessageToLLM]
  );

  /**
   * 处理键盘事件
   */
  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
      if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        sendMessage();
      } else if (e.key === 'Escape' && editingMessage) {
        // ESC键取消编辑
        handleCancelEdit();
      }
    },
    [sendMessage, editingMessage]
  );

  /**
   * 自动调整textarea高度
   */
  const autoResizeTextarea = useCallback(() => {
    const textarea = inputRef.current;
    if (textarea) {
      textarea.style.height = 'auto';
      const newHeight = Math.min(textarea.scrollHeight, 120);
      textarea.style.height = `${newHeight}px`;
    }
  }, []);

  /**
   * 处理输入变化
   */
  const handleInputChange = useCallback(
    (e: React.ChangeEvent<HTMLTextAreaElement>) => {
      setInputValue(e.target.value);
      autoResizeTextarea();
    },
    [autoResizeTextarea]
  );

  /**
   * 处理编辑消息
   * @param content 消息内容
   * @param index 消息索引
   */
  const handleEditMessage = useCallback((content: string, index: number) => {
    const message = messages[index];
    if (!message) return;

    setEditingMessage({
      content,
      index,
      originalMessage: message,
    });
    setInputValue(content);
    
    // 聚焦到输入框并自动调整高度
    setTimeout(() => {
      if (inputRef.current) {
        inputRef.current.focus();
        autoResizeTextarea();
      }
    }, 100);
  }, [messages, autoResizeTextarea]);

  /**
   * 取消编辑
   */
  const handleCancelEdit = useCallback(() => {
    setEditingMessage(null);
    setInputValue('');
  }, []);

  /**
   * 处理接收到的语音文本
   */
  const handleVoiceTextReceived = useCallback((text: string) => {
    const trimmedText = text.trim();
    if (!trimmedText) return;

    const inputElement = inputRef.current;
    if (inputElement) {
      const start = inputElement.selectionStart || inputValue.length;
      const end = inputElement.selectionEnd || inputValue.length;

      const beforeCursor = inputValue.substring(0, start);
      const afterCursor = inputValue.substring(end);

      const newValue = beforeCursor + trimmedText + afterCursor;
      setInputValue(newValue);

      sttSegmentLengthRef.current = trimmedText.length;

      const newCursorPos = start + trimmedText.length;
      inputElement.focus();
      inputElement.setSelectionRange(newCursorPos, newCursorPos);
    }
  }, [inputValue]);

  /**
   * 处理语音状态变化
   */
  const handleVoiceStatusChange = useCallback(
    (status: 'idle' | 'recording' | 'finalizing' | 'error') => {
      setVoiceStatus(status);
      setIsRecording(status === 'recording');

      if (status === 'idle') {
        sttSegmentLengthRef.current = 0;
      }
    },
    []
  );

  /**
   * 处理音量变化
   */
  const handleVolumeChange = useCallback((dataArray: Uint8Array) => {
    setVolumeData(dataArray);
  }, []);

  /**
   * 处理语音错误
   */
  const handleVoiceError = useCallback((error: string) => {
    console.error('语音输入错误:', error);
    // 添加错误消息到聊天
    setMessages(prev => [
      ...prev,
      {
        id: generateId(),
        role: 'assistant',
        content: '',
        timestamp: new Date(),
        error: `语音输入错误: ${error}`,
      },
    ]);
  }, []);

  /**
   * 处理关闭按钮点击
   * 发送事件通知窗口管理器关闭窗口
   */
  const handleClose = useCallback(() => {
    // 如果有正在进行的请求，先中止
    chatService.abort();
    emit('chat-page-close');
  }, []);

  return (
    <div className="chat-page">
      {/* 头部 */}
      <div className="chat-page-header" data-tauri-drag-region>
        <span className="chat-page-title">消息记录</span>
        <div className="chat-page-actions">
          
          <button
            className="chat-page-btn minimize"
            onClick={handleClose}
            title="关闭"
          >
            ×
          </button>
        </div>
      </div>

      {/* 消息区域 */}
      <div
        className="chat-page-messages"
        ref={messagesContainerRef}
        onScroll={handleScroll}
      >
        {messages.map((message, index) => (
          <ChatMessage
            key={message.id}
            message={message}
            messageIndex={index}
            onRetry={message.error ? () => handleRetry(message.id) : undefined}
            onEditMessage={handleEditMessage}
            isEditing={editingMessage?.index === index}
            isFaded={editingMessage !== null && index >= editingMessage.index}
            reasoningDuration={message.reasoningDuration}
          />
        ))}

        <div ref={messagesEndRef} />
        <ChatGPTWaveform dataArray={volumeData || new Uint8Array(0)} isActive={isRecording} />
      </div>

      {/* 输入区域 */}
      <div className="chat-page-input-area">
        {editingMessage && (
          <div className="edit-indicator">
            <span>编辑模式 - 按ESC取消</span>
          </div>
        )}
        <textarea
          ref={inputRef}
          className="chat-page-input"
          placeholder={
            editingMessage
              ? '编辑消息...'
              : isLoading
              ? 'AI正在思考中...'
              : '输入消息...'
          }
          value={inputValue}
          onChange={handleInputChange}
          onKeyDown={handleKeyDown}
          disabled={isLoading}
          rows={1}
        />
        <VoiceInput
          onTextReceived={handleVoiceTextReceived}
          onStatusChange={handleVoiceStatusChange}
          onError={handleVoiceError}
          onVolumeChange={handleVolumeChange}
        />
        <button
          className="send-btn"
          onClick={sendMessage}
          disabled={!inputValue.trim() || isLoading}
          title="发送消息"
        >
          {editingMessage ? '✓' : '➤'}
        </button>
      </div>
    </div>
  );
}
