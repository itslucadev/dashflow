"""Sync & Backup parity video: Tinycast | Dashflow with identical inputs, then the Dashflow-only
settings-file clip (Tinycast's real ~/.config file was not touched). No speed changes.
  python3 tools/export-backup-parity.py   (after bun tools/record-backup-parity.mjs)"""
from pathlib import Path
import subprocess,json
native=Path(__file__).resolve().parents[1]
out=native.parents[1]/'captures/parity/2026-11-22-sync-backup'
video=out/'video'
run=lambda args:subprocess.run(args,check=True)
run(['swift',str(native/'tools/parity-labels.swift'),str(video/'labels.png')])
run(['swift',str(native/'tools/shelf-label.swift'),str(video/'label-settings-file.png'),'1800','Dashflow only: settings file edited by another process (Tinycast not exercised, personal file)'])
H=700
enc=['-c:v','libx264','-bf','0','-preset','fast','-crf','18','-pix_fmt','yuv420p','-r','30']
pair=video/'part-pair.mp4'
scale=f'tpad=stop_mode=clone:stop_duration=30,fps=30,scale=900:{H},setsar=1,setpts=PTS-STARTPTS'
run(['ffmpeg','-y','-hide_banner','-loglevel','error','-i',str(video/'tinycast-backup.mov'),'-i',str(video/'dashflow-backup.mov'),'-loop','1','-i',str(video/'labels.png'),'-filter_complex',
 f'[0:v]{scale}[a];[1:v]{scale}[b];[a][b]hstack=inputs=2,pad=1800:{H+64}:0:64:color=0x12171f[p];[p][2:v]overlay=0:0[v]','-map','[v]','-t','16',*enc,str(pair)])
single=video/'part-settings-file.mp4'
run(['ffmpeg','-y','-hide_banner','-loglevel','error','-i',str(video/'dashflow-settings-file.mov'),'-loop','1','-i',str(video/'label-settings-file.png'),'-filter_complex',
 f'[0:v]{scale}[a];[a]pad=1800:{H+64}:450:64:color=0x12171f[p];[p][1:v]overlay=0:10[v]','-map','[v]','-t','14',*enc,str(single)])
target=out/'comparison-sync-backup.mp4'
run(['ffmpeg','-y','-hide_banner','-loglevel','error','-i',str(pair),'-i',str(single),'-filter_complex','[0:v][1:v]concat=n=2:v=1[v]','-map','[v]',*enc,'-movflags','+faststart',str(target)])
for p in (pair,single,video/'labels.png',video/'label-settings-file.png'):p.unlink()
run(['ffmpeg','-y','-v','error','-ss','6','-i',str(target),'-frames:v','1',str(out/'poster-sync-backup.png')])
print(json.loads(subprocess.check_output(['ffprobe','-v','quiet','-show_entries','format=duration','-of','json',str(target)])))
