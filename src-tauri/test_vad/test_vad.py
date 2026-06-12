#!/usr/bin/env python3
import os
import sys
import numpy as np

print("=== Silero VAD 测试程序 (Python) ===\n")

model_path = "../models/silero_vad.onnx"

print(f"1. 检查模型文件: {model_path}")
if os.path.exists(model_path):
    size_kb = os.path.getsize(model_path) / 1024
    print(f"   ✅ 模型文件存在 (大小: {size_kb:.0f} KB)")
else:
    print("   ❌ 模型文件不存在")
    sys.exit(1)

print("\n2. 检查 ONNX Runtime DLL...")
dll_paths = [
    "onnxruntime.dll",
    "../onnxruntime.dll",
]

dll_found = False
for dll_path in dll_paths:
    if os.path.exists(dll_path):
        size_kb = os.path.getsize(dll_path) / 1024
        print(f"   ✅ onnxruntime.dll 存在: {dll_path} (大小: {size_kb:.0f} KB)")
        dll_found = True
        break

if not dll_found:
    print("   ❌ onnxruntime.dll 不存在")
    sys.exit(1)

print("\n3. 尝试加载 ONNX Runtime...")
try:
    import onnxruntime as ort
    print("   ✅ ONNX Runtime 加载成功")
    print(f"   版本: {ort.__version__}")
except ImportError:
    print("   ❌ ONNX Runtime 加载失败")
    print("   请安装: pip install onnxruntime")
    sys.exit(1)

print("\n4. 尝试加载 VAD 模型...")
try:
    session = ort.InferenceSession(model_path, providers=['CPUExecutionProvider'])
    print("   ✅ VAD 模型加载成功")
    print(f"   输入数量: {len(session.get_inputs())}")
    print(f"   输出数量: {len(session.get_outputs())}")
    
    print("\n   模型输入:")
    for input in session.get_inputs():
        print(f"   - {input.name}: {input.shape}")
    
    print("\n   模型输出:")
    for output in session.get_outputs():
        print(f"   - {output.name}: {output.shape}")
    
    print("\n5. 测试音频处理...")
    test_samples = np.zeros((1, 512), dtype=np.float32)
    sr = np.array([16000], dtype=np.int64)
    state = np.zeros((2, 1, 128), dtype=np.float32)
    
    inputs = {
        'input': test_samples,
        'sr': sr,
        'state': state
    }
    
    outputs = session.run(None, inputs)
    prob = outputs[0][0][0]
    
    print(f"   ✅ 音频处理成功")
    print(f"   语音概率: {prob:.4f}")
    if prob > 0.6:
        print("   检测结果: 语音")
    else:
        print("   检测结果: 静音")
    
    print("\n✅ VAD 模型测试成功！可以正常使用")
    
except Exception as e:
    print(f"   ❌ VAD 模型测试失败")
    print(f"   错误: {e}")
    import traceback
    traceback.print_exc()

print("\n6. VAD 配置参数:")
print("   采样率: 16000 Hz")
print("   声道: Mono (1)")
print("   窗口大小: 512 samples (32ms)")
print("   阈值: 0.6")
print("   静音停止时间: 300ms")

print("\n=== 测试完成 ===")
