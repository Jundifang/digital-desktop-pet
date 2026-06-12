import { useState, useCallback, useMemo, useEffect, useRef } from 'react';
import { marked } from 'marked';
import DOMPurify from 'dompurify';
import { Volume2, VolumeX, Loader2 } from 'lucide-react';
import { ttsService, TTSStatus } from '../../services/ttsService';
import { Thinking } from '../Thinking';
import type { ChatMessage as ChatMessageType } from '../../services/chatService';
import './ChatMessage.css';

/**
 * ChatMessage组件属性
 */
interface ChatMessageProps {
  message: ChatMessageType;
  messageIndex?: number;
  onRetry?: () => void;
  onEditMessage?: (content: string, index: number) => void;
  isEditing?: boolean;
  isFaded?: boolean;
  reasoningDuration?: number;
}

/**
 * 配置marked选项
 */
const configureMarked = () => {
  marked.setOptions({
    breaks: true,
    gfm: true,
  });
};

configureMarked();

/**
 * 将Markdown转换为安全的HTML
 * @param markdown Markdown文本
 * @returns 安全的HTML字符串
 */
const renderMarkdown = (markdown: string): string => {
  if (!markdown) return '';

  try {
    const rawHtml = marked.parse(markdown) as string;
    return DOMPurify.sanitize(rawHtml, {
      ALLOWED_TAGS: [
        'p', 'br', 'strong', 'em', 'u', 's', 'del',
        'h1', 'h2', 'h3', 'h4', 'h5', 'h6',
        'ul', 'ol', 'li',
        'blockquote', 'code', 'pre',
        'a', 'img',
        'table', 'thead', 'tbody', 'tr', 'th', 'td',
        'hr'
      ],
      ALLOWED_ATTR: ['href', 'title', 'src', 'alt', 'target'],
    });
  } catch (error) {
    console.error('Markdown渲染错误:', error);
    return DOMPurify.sanitize(markdown);
  }
};

/**
 * 格式化时间戳
 * @param date 日期对象
 * @returns 格式化后的时间字符串
 */
const formatTime = (date: Date): string => {
  return date.toLocaleTimeString('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
  });
};

/**
 * 聊天消息组件
 * 支持Markdown渲染、思考过程折叠和TTS播放
 */
export function ChatMessage({ message, messageIndex, onRetry, onEditMessage, isEditing, isFaded, reasoningDuration }: ChatMessageProps) {
  const [ttsStatus, setTtsStatus] = useState<TTSStatus>('idle');
  const [isHovering, setIsHovering] = useState(false);
  const setTtsStatusRef = useRef(setTtsStatus);

  useEffect(() => {
    setTtsStatusRef.current = setTtsStatus;
  });

  useEffect(() => {
    const handleStatusChange = (status: TTSStatus, changedMessageId?: string) => {
      if (!changedMessageId || changedMessageId === message.id) {
        setTtsStatusRef.current(status);
      }
    };

    ttsService.setCallbacks({
      onStatusChange: handleStatusChange,
      onError: (error) => {
        console.error('TTS播放错误:', error);
      },
    });

    return () => {
      ttsService.clearCallbacks();
    };
  }, [message.id]);

  /**
   * 处理TTS播放/停止
   */
  const handleTtsToggle = useCallback(async () => {
    const textToPlay = message.content;
    await ttsService.toggle(textToPlay, {}, message.id);
  }, [message.content, message.id]);

  // 渲染Markdown内容
  const renderedContent = useMemo(() => {
    return renderMarkdown(message.content);
  }, [message.content]);

  const isUser = message.role === 'user';
  const hasReasoning = !!message.reasoning && message.reasoning.trim().length > 0;
  const isError = !!message.error;
  const isStreaming = message.isStreaming;

  // 计算思考开始和结束时间
  const reasoningStartTime = useMemo(() => {
    if (!hasReasoning) return undefined;
    return new Date(message.timestamp.getTime() - (reasoningDuration || 0));
  }, [hasReasoning, message.timestamp, reasoningDuration]);

  const reasoningEndTime = useMemo(() => {
    if (isStreaming || !hasReasoning) return undefined;
    return message.timestamp;
  }, [isStreaming, hasReasoning, message.timestamp]);

  return (
    <div
      className={`chat-message ${isUser ? 'user' : 'assistant'} ${isError ? 'error' : ''}`}
      onMouseEnter={() => setIsHovering(true)}
      onMouseLeave={() => setIsHovering(false)}
    >
      {/* 消息内容区域 */}
      <div className="message-content-wrapper">
        {/* 思考过程（仅AI消息显示） */}
        {!isUser && hasReasoning && (
          <Thinking
            thinking={message.reasoning}
            startTime={reasoningStartTime}
            endTime={reasoningEndTime}
          />
        )}

        {/* 消息气泡和操作按钮容器 */}
        <div className="message-bubble-container">
          {/* 主消息内容 */}
          <div className="message-bubble">
            {/* 消息文本 */}
            {isStreaming && !message.content ? (
              <div className="skeleton-loader">
                <span className="skeleton-dot"></span>
                <span className="skeleton-dot"></span>
                <span className="skeleton-dot"></span>
              </div>
            ) : (
              <div
                className="message-text markdown-body"
                dangerouslySetInnerHTML={{ __html: renderedContent }}
              />
            )}

            {/* 流式响应指示器 */}
            {isStreaming && message.content && (
              <span className="streaming-cursor">▋</span>
            )}
          </div>

          {/* 操作按钮区域 */}
          {isUser && !isStreaming && !isEditing && message.content && (
            <div className={`message-actions ${isHovering ? 'visible' : ''}`}>
              <button
                className="action-button"
                onClick={() => {
                  if (onEditMessage && messageIndex !== undefined) {
                    onEditMessage(message.content, messageIndex);
                  }
                }}
                aria-label="编辑消息"
                title="编辑消息"
              >
                ✎
              </button>
            </div>
          )}

          {/* 操作按钮区域（仅AI消息且非流式时显示） */}
          {!isUser && !isStreaming && message.content && (
            <div className={`message-actions ${isHovering ? 'visible' : ''}`}>
              <button
                className={`action-button tts-button ${ttsStatus === 'playing' ? 'playing' : ''}`}
                onClick={handleTtsToggle}
                aria-label={ttsStatus === 'playing' ? '停止播放' : '播放语音'}
                title={ttsStatus === 'playing' ? '停止播放' : '播放语音'}
              >
                {ttsStatus === 'loading' ? (
                  <Loader2 size={14} className="spin" />
                ) : ttsStatus === 'playing' ? (
                  <VolumeX size={14} />
                ) : (
                  <Volume2 size={14} />
                )}
              </button>
            </div>
          )}
        </div>

        {/* 错误提示 */}
        {isError && (
          <div className="message-error">
            <span className="error-text">{message.error}</span>
            {onRetry && (
              <button className="retry-button" onClick={onRetry}>
                重试
              </button>
            )}
          </div>
        )}

        {/* 时间戳 - 默认隐藏，悬浮时显示 */}
        <div className={`message-meta ${isHovering ? 'visible' : ''}`}>
          <span className="message-time">{formatTime(message.timestamp)}</span>
        </div>
      </div>
    </div>
  );
}

export default ChatMessage;
