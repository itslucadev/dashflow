"""Pair real recordings without motion interpolation or playback-speed changes."""
from pathlib import Path
import subprocess,json,base64
native=Path(__file__).resolve().parents[1]
out=native.parents[1]/'captures/parity/2026-11-14-emoji'
run=lambda args:subprocess.run(args,check=True)
run(['swift',str(native/'tools/parity-labels.swift'),str(out/'labels.png')])
pairs=[('emoji','Emoji Picker',26,570),('settings-emoji','Emoji-Einstellungen',8,700),('settings-all','Neue Modul-Einstellungen',24,700)]
for name,title,duration,height in pairs:
 left,right=[out/f'{app}-{name}.mov' for app in ['tinycast','dashflow']]
 if not left.exists() or not right.exists():continue
 filters=f'[0:v]tpad=stop_mode=clone:stop_duration=30,fps=30,scale=900:{height},setsar=1,setpts=PTS-STARTPTS[a];[1:v]tpad=stop_mode=clone:stop_duration=30,fps=30,scale=900:{height},setsar=1,setpts=PTS-STARTPTS[b];[a][b]hstack=inputs=2:shortest=1,pad=1800:{height+64}:0:64:color=0x12171f[p];[p][2:v]overlay=0:0:shortest=1[v]'
 target=out/f'comparison-{name}.mp4'
 run(['ffmpeg','-y','-hide_banner','-loglevel','error','-i',str(left),'-i',str(right),'-loop','1','-i',str(out/'labels.png'),'-filter_complex',filters,'-map','[v]','-t',str(duration),'-c:v','libx264','-bf','0','-preset','fast','-crf','18','-pix_fmt','yuv420p','-movflags','+faststart',str(target)])
 run(['ffmpeg','-y','-v','error','-i',str(target),'-frames:v','1',str(out/f'poster-{name}.png')])
 print(name,json.loads(subprocess.check_output(['ffprobe','-v','quiet','-show_entries','format=duration','-of','json',str(target)])))
