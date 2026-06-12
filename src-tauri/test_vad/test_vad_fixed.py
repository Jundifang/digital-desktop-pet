#!/usr/bin/env python3
import os
import sys
import numpy as np
import wave

print("=== Silero VAD 修复测试程序 ===\n")

# 获取脚本所在目录
script_dir = os.path.dirname(os.path.abspath(__file__))
project_root = os.path.abspath(os.path.join(script_dir, "../.."))

wav_path = os.path.join(project_root, "tools/whisper/test/test.wav")
model_path = os.path.join(project_root, "models/silero_vad.onnx")

print(f"项目根目录: {project_root}")
print(f"脚本目录: {script_dir}")

print(f"\n1. 检查 WAV 文件: {wav_path}")
if os.path.exists(wav_path):
    size_kb = os.path.getsize(wav_path) / 1024
    print(f"   ✅ WAV 文件存在 (大小: {size_kb:.0f} KB)")
else:
    print("   ❌ WAV 文件不存在")
    sys.exit(1)

print(f"\n2. 检查模型文件: {model_path}")
if os.path.exists(model_path):
    size_kb = os.path.getsize(model_path) / 1024
    print(f"   ✅ 模型文件存在 (大小: {size_kb:.0f} KB)")
else:
    print("   ❌ 模型文件不存在")
    sys.exit(1)

print("\n3. 加载 ONNX Runtime...")
try:
    import onnxruntime as ort
    print("   ✅ ONNX Runtime 加载成功")
    print(f"   版本: {ort.__version__}")
except ImportError:
    print("   ❌ ONNX Runtime 加载失败")
    sys.exit(1)

print("\n4. 加载 VAD 模型...")
session = ort.InferenceSession(model_path, providers=['CPUExecutionProvider'])
print("   ✅ VAD 模型加载成功")

print("\n5. 读取 WAV 文件...")
try:
    with wave.open(wav_path, 'rb') as wav_file:
        n_channels = wav_file.getnchannels()
        sample_width = wav_file.getsampwidth()
        framerate = wav_file.getframerate()
        n_frames = wav_file.getnframes()
        duration = n_frames / framerate
        
        print(f"   声道数: {n_channels}")
        print(f"   采样宽度: {sample_width} bytes")
        print(f"   采样率: {framerate} Hz")
        print(f"   总帧数: {n_frames}")
        print(f"   时长: {duration:.2f} 秒")
        
        # 读取音频数据
        raw_data = wav_file.readframes(n_frames)
        
        # 转换为 numpy 数组
        if sample_width == 2:
            audio_data = np.frombuffer(raw_data, dtype=np.int16)
        elif sample_width == 4:
            audio_data = np.frombuffer(raw_data, dtype=np.int32)
        else:
            print(f"   ❌ 不支持的采样宽度: {sample_width}")
            sys.exit(1)
        
        # 转换为 float32 并归一化到 [-1, 1]
        audio_data = audio_data.astype(np.float32) / np.iinfo(np.int16).max
        
        # 如果是立体声，转换为单声道
        if n_channels == 2:
            audio_data = audio_data.reshape(-1, 2).mean(axis=1)
            print("   已转换为单声道")
        
        print(f"   样本数: {len(audio_data)}")
        
except Exception as e:
    print(f"   ❌ 读取 WAV 文件失败: {e}")
    sys.exit(1)

print("\n6. 重采样到 16kHz...")
if framerate != 16000:
    # 简单的线性重采样
    ratio = 16000 / framerate
    new_length = int(len(audio_data) * ratio)
    indices = np.linspace(0, len(audio_data) - 1, new_length)
    audio_data = np.interp(indices, np.arange(len(audio_data)), audio_data)
    print(f"   已重采样到 16kHz，新样本数: {len(audio_data)}")
else:
    print("   已经是 16kHz，无需重采样")

print("\n7. 执行 VAD 检测（修复后的格式）...")

# 分帧处理
frame_size = 512  # 32ms at 16kHz
hop_size = 256    # 16ms hop
context_size = 64  # 上下文大小

speech_probs = []
speech_frames = []

# 初始化状态
state = np.zeros((2, 1, 128), dtype=np.float32)
sr = np.array([16000], dtype=np.int64)
context = np.zeros(context_size, dtype=np.float32)

# 处理每一帧
for i in range(0, len(audio_data) - frame_size + 1, hop_size):
    frame = audio_data[i:i + frame_size]
    
    # 如果帧长度不足，补零
    if len(frame) < frame_size:
        frame = np.pad(frame, (0, frame_size - len(frame)), mode='constant')
    
    # 准备输入（修复后的格式）
    input_with_context = np.concatenate([context, frame])
    input_frame = input_with_context.reshape(1, -1).astype(np.float32)
    
    inputs = {
        'input': input_frame,
        'state': state,
        'sr': sr
    }
    
    # 运行推理
    outputs = session.run(None, inputs)
    prob = outputs[0][0][0]
    state = outputs[1]  # 更新状态
    
    # 更新上下文
    if len(frame) >= context_size:
        context = frame[-context_size:]
    
    speech_probs.append(prob)
    
    if prob > 0.6:
        speech_frames.append(i)

print(f"   处理帧数: {len(speech_probs)}")
print(f"   检测到语音的帧数: {len(speech_frames)}")

if speech_probs:
    print(f"   最大语音概率: {max(speech_probs):.4f}")
    print(f"   最小语音概率: {min(speech_probs):.4f}")
    print(f"   平均语音概率: {sum(speech_probs)/len(speech_probs):.4f}")

print("\n8. 语音检测结果:")
if speech_frames:
    # 找出连续的语音段
    speech_segments = []
    start = speech_frames[0]
    prev = speech_frames[0]
    
    for frame in speech_frames[1:]:
        if frame - prev > hop_size * 2:  # 如果间隔超过2帧，认为是新的语音段
            speech_segments.append((start, prev))
            start = frame
        prev = frame
    
    speech_segments.append((start, prev))
    
    print(f"   检测到 {len(speech_segments)} 个语音段:")
    for i, (start, end) in enumerate(speech_segments, 1):
        start_time = start / 16000
        end_time = (end + frame_size) / 16000
        print(f"   语音段 {i}: {start_time:.2f}s - {end_time:.2f}s (时长: {end_time - start_time:.2f}s)")
else:
    print("   未检测到语音")

print("\n9. 语音概率分布:")
prob_ranges = [
    (0.0, 0.2, "静音"),
    (0.2, 0.4, "可能静音"),
    (0.4, 0.6, "不确定"),
    (0.6, 0.8, "可能语音"),
    (0.8, 1.0, "语音")
]

for min_prob, max_prob, label in prob_ranges:
    count = sum(1 for p in speech_probs if min_prob <= p < max_prob)
    percentage = (count / len(speech_probs) * 100) if speech_probs else 0
    bar = "█" * int(percentage / 2)
    print(f"   {label:12s} [{min_prob:.1f}, {max_prob:.1f}): {count:4d} 帧 ({percentage:5.1f}%) {bar}")

print("\n10. 检测结论:")
if speech_frames:
    print("   ✅ 成功检测到语音！")
    print(f"   语音帧占比: {len(speech_frames)/len(speech_probs)*100:.1f}%")
else:
    print("   ❌ 未检测到语音")

print("\n✅ VAD 修复测试完成！")
