import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { AudioPlayer } from '../components/AudioPlayer/AudioPlayer';
import './TtsTestPage.css';

export function TtsTestPage() {
  const [isListening, setIsListening] = useState(false);
  const [status, setStatus] = useState<string>('未初始化');
  const [logs, setLogs] = useState<string[]>([]);

  const addLog = (message: string) => {
    const timestamp = new Date().toLocaleTimeString();
    setLogs(prev => [...prev, `[${timestamp}] ${message}`]);
  };

  const initializePipeline = async () => {
    try {
      setStatus('正在初始化...');
      addLog('开始初始化语音管道...');

      await invoke('init_voice_pipeline');
      addLog('语音管道初始化成功');

      setStatus('已初始化');
    } catch (error) {
      setStatus('初始化失败');
      addLog(`初始化失败: ${error}`);
      console.error('Failed to initialize pipeline:', error);
    }
  };

  const startPipeline = async () => {
    try {
      setStatus('正在启动...');
      addLog('启动语音管道...');

      await invoke('start_voice_pipeline');
      addLog('语音管道启动成功');

      setStatus('运行中');
      setIsListening(true);
    } catch (error) {
      setStatus('启动失败');
      addLog(`启动失败: ${error}`);
      console.error('Failed to start pipeline:', error);
    }
  };

  const stopPipeline = async () => {
    try {
      setStatus('正在停止...');
      addLog('停止语音管道...');

      await invoke('stop_voice_pipeline');
      addLog('语音管道已停止');

      setStatus('已停止');
      setIsListening(false);
    } catch (error) {
      setStatus('停止失败');
      addLog(`停止失败: ${error}`);
      console.error('Failed to stop pipeline:', error);
    }
  };

  const testTts = async () => {
    try {
      addLog('测试TTS语音合成...');
      await invoke('test_voice_pipeline');
      addLog('TTS测试完成');
    } catch (error) {
      addLog(`TTS测试失败: ${error}`);
      console.error('Failed to test TTS:', error);
    }
  };

  const listenTtsEvents = async () => {
    try {
      addLog('开始监听TTS事件...');
      await invoke('listen_tts_events');
      addLog('TTS事件监听已启动');
    } catch (error) {
      addLog(`监听TTS事件失败: ${error}`);
      console.error('Failed to listen TTS events:', error);
    }
  };

  useEffect(() => {
    const handleTtsAudioChunk = (event: CustomEvent<Uint8Array>) => {
      addLog(`收到音频块: ${event.detail.length} 字节`);
    };

    const handleTtsEnd = () => {
      addLog('TTS语音合成结束');
    };

    const handleTtsError = (event: CustomEvent<string>) => {
      addLog(`TTS错误: ${event.detail}`);
    };

    window.addEventListener('tts-audio-chunk', handleTtsAudioChunk as EventListener);
    window.addEventListener('tts-end', handleTtsEnd as EventListener);
    window.addEventListener('tts-error', handleTtsError as EventListener);

    return () => {
      window.removeEventListener('tts-audio-chunk', handleTtsAudioChunk as EventListener);
      window.removeEventListener('tts-end', handleTtsEnd as EventListener);
      window.removeEventListener('tts-error', handleTtsError as EventListener);
    };
  }, []);

  return (
    <div className="tts-test-page">
      <h1>TTS 流式播放测试</h1>

      <div className="status-panel">
        <h2>状态</h2>
        <div className="status-item">
          <span className="label">管道状态:</span>
          <span className={`value ${status === '运行中' ? 'running' : ''}`}>
            {status}
          </span>
        </div>
        <div className="status-item">
          <span className="label">监听状态:</span>
          <span className={`value ${isListening ? 'listening' : ''}`}>
            {isListening ? '监听中' : '未监听'}
          </span>
        </div>
      </div>

      <div className="audio-player-panel">
        <h2>音频播放器</h2>
        <AudioPlayer sampleRate={22050} channels={1} />
      </div>

      <div className="control-panel">
        <h2>控制</h2>
        <div className="button-group">
          <button
            onClick={initializePipeline}
            disabled={status === '运行中'}
            className="btn btn-primary"
          >
            初始化管道
          </button>
          <button
            onClick={startPipeline}
            disabled={status !== '已初始化' && status !== '已停止'}
            className="btn btn-success"
          >
            启动管道
          </button>
          <button
            onClick={stopPipeline}
            disabled={status !== '运行中'}
            className="btn btn-danger"
          >
            停止管道
          </button>
        </div>
        <div className="button-group">
          <button
            onClick={testTts}
            disabled={status !== '运行中'}
            className="btn btn-warning"
          >
            测试TTS
          </button>
          <button
            onClick={listenTtsEvents}
            disabled={status !== '运行中'}
            className="btn btn-info"
          >
            监听TTS事件
          </button>
        </div>
      </div>

      <div className="log-panel">
        <h2>日志</h2>
        <div className="log-container">
          {logs.length === 0 ? (
            <div className="log-empty">暂无日志</div>
          ) : (
            logs.map((log, index) => (
              <div key={index} className="log-entry">
                {log}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
