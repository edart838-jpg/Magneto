# Modèles : adresse et empreinte SHA-256. Lu par scripts/fetch-models.sh.
SHERPA=https://github.com/k2-fsa/sherpa-onnx/releases/download

# Français : Kroko 64-L, à la source (Banafo, CC BY-SA).
FR_URL=https://huggingface.co/Banafo/Kroko-ASR/resolve/main/Kroko-FR-Community-64-L-Streaming-001.data
FR_SHA=1af97abc84f28c6765e50d62307d1ac477b50e7fc2e62d6704d6288e7c863d80

# Anglais : Kroko léger (Banafo, CC BY-SA), préparé par sherpa-onnx.
EN_URL=$SHERPA/asr-models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06.tar.bz2
EN_SHA=c8676e5ff9ac2a85296e53ee0fd4d5fb1db6770e7a7647166eeafe349ade6834

# Voix : pyannote segmentation 3.0 (MIT) et empreintes CAM++ de WeSpeaker (CC BY 4.0).
SEG_URL=$SHERPA/speaker-segmentation-models/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2
SEG_SHA=24615ee884c897d9d2ba09bb4d30da6bb1b15e685065962db5b02e76e4996488
EMB_URL=$SHERPA/speaker-recongition-models/wespeaker_en_voxceleb_CAM++.onnx
EMB_SHA=00eddc01af58afef93d870df1138e41711619b4b7c1c505b48106ee003daa833

# Français léger : sert de son d'essai, et de secours avec MAGNETO_FR=leger.
FRL_URL=$SHERPA/asr-models/sherpa-onnx-streaming-zipformer-fr-kroko-2025-08-06.tar.bz2
FRL_SHA=e6ffd3dc43725cd6c8137b05c739f15607d0df946b9b90eb141e10059efca024

# Application Professional : Parakeet TDT 0.6B v3 (NVIDIA, CC BY 4.0), pour la seconde passe.
PRO_URL=$SHERPA/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2
PRO_SHA=a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1
