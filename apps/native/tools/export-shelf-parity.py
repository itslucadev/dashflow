"""Stack the Clippy and Dashflow shelf recordings (same input timeline) into one labelled video.
No speed changes or interpolation. Run after record-shelf-parity.mjs for both apps."""
from pathlib import Path
import subprocess, json
native = Path(__file__).resolve().parents[1]
out = native.parents[1] / 'captures/parity/2026-11-20-shelf-icloud'
vid = out / 'video'
run = lambda args: subprocess.run(args, check=True)
W, H = 1600, 404
labels = {'top': 'Clippy (original app, reference for the shelf - Tinycast has no clipboard shelf)', 'bottom': 'Dashflow (native build)'}
for k, v in labels.items():
    run(['swift', str(native / 'tools/shelf-label.swift'), str(vid / f'label-{k}.png'), str(W), v])
f = (f'[0:v]fps=30,scale={W}:{H},setsar=1,setpts=PTS-STARTPTS[a];[1:v]fps=30,scale={W}:{H},setsar=1,setpts=PTS-STARTPTS[b];'
     f'[2:v][a][3:v][b]vstack=inputs=4[v]')
target = vid / 'comparison-shelf.mp4'
run(['ffmpeg', '-y', '-hide_banner', '-loglevel', 'error', '-i', str(vid / 'clippy-shelf.mov'), '-i', str(vid / 'dashflow-shelf.mov'),
     '-i', str(vid / 'label-top.png'), '-i', str(vid / 'label-bottom.png'), '-filter_complex', f, '-map', '[v]', '-t', '20',
     '-c:v', 'libx264', '-bf', '0', '-preset', 'fast', '-crf', '18', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', str(target)])
run(['ffmpeg', '-y', '-v', 'error', '-ss', '11.5', '-i', str(target), '-frames:v', '1', str(vid / 'poster-shelf.png')])
print(json.loads(subprocess.check_output(['ffprobe', '-v', 'quiet', '-show_entries', 'format=duration', '-of', 'json', str(target)])))
