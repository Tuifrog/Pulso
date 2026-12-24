# Run from the repository root with FFmpeg and Python 3 on PATH.
param([string]$Ffmpeg = "ffmpeg", [string]$Python = "python", [switch]$GenerateOnly)
foreach ($tool in 'Ffmpeg','Python') {
    $command = Get-Command (Get-Variable $tool -ValueOnly) -CommandType Application -ErrorAction Stop | Select-Object -First 1
    Set-Variable $tool $command.Source
}
$ErrorActionPreference="Stop"
$env:PULSO_SAMPLES=Join-Path (Get-Location).Path ("target\samples-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory "$env:PULSO_SAMPLES\disco\BDMV\STREAM","$env:PULSO_SAMPLES\disco\BDMV\PLAYLIST" -Force | Out-Null
Push-Location $env:PULSO_SAMPLES
function New-PulsoSample {
    & $Ffmpeg -loglevel error @args
    if($LASTEXITCODE -ne 0){throw "FFmpeg failed"}
}
try {
    $song="M"+[char]0xFA+"sica test.mp3"
    New-PulsoSample -f lavfi -i anullsrc=r=44100:cl=stereo -t 16 '-c:a' libmp3lame $song
    New-PulsoSample -f lavfi -i testsrc2=size=1920x1080:rate=30 -f lavfi -i anullsrc=r=48000:cl=stereo -t 18 '-c:a' aac '-c:v' libx264 -threads 3 -preset veryfast -crf 22 -g 30 amostra.mp4
    New-PulsoSample -i amostra.mp4 -t 3 '-c:v' copy -an semaudio.mp4
    New-PulsoSample -i amostra.mp4 -t 5 -c copy -mpegts_m2ts_mode 1 -f mpegts disco\BDMV\STREAM\00001.m2ts
    New-PulsoSample -i amostra.mp4 -t 4 '-c:v' copy '-c:a' ac3 -mpegts_m2ts_mode 1 -f mpegts disco\BDMV\STREAM\00002.m2ts
    foreach($ext in 'mkv','mov','m4v','ts'){New-PulsoSample -i amostra.mp4 -t 4 -c copy "sample.$ext"}
    New-PulsoSample -f lavfi -i color=c=0xEE3366:s=512x512 '-frames:v' 1 art.jpg
    New-PulsoSample -i $song -i art.jpg -map 0:a -map 1:v -c copy -id3v2_version 3 -metadata album='Horizonte' -metadata artist='Pulso' -metadata track='4/12' '-metadata:s:v' comment='Cover (front)' tagged.mp3
    New-PulsoSample -i amostra.mp4 -t 4 -s 640x360 '-c:v' mpeg4 '-c:a' libmp3lame sample.avi
    New-PulsoSample -i amostra.mp4 -t 4 -s 640x360 '-c:v' wmv2 '-c:a' wmav2 sample.wmv
    New-PulsoSample -i amostra.mp4 -t 4 -s 640x360 '-c:v' libvpx -deadline realtime -threads 3 '-c:a' libvorbis sample.webm
    New-PulsoSample -i sample.webm '-c:v' libvpx-vp9 -deadline realtime -threads 4 '-c:a' libopus vp9opus.webm
    New-PulsoSample -f lavfi -i sine=frequency=440:sample_rate=48000 -t 1 -ac 2 '-c:a' ac3 tone.ac3
    New-PulsoSample -i amostra.mp4 -f lavfi -i sine=frequency=880:sample_rate=48000 -map 0:v -map 0:a -map 1:a -t 12 '-c:v' copy '-c:a' aac '-metadata:s:a:0' language=por '-metadata:s:a:1' language=eng dual.mp4
    foreach($ext in 'wav','flac','m4a','aac','wma'){
        New-PulsoSample -f lavfi -i sine=frequency=440:sample_rate=44100 -t 5 -ac 2 "audio.$ext"
    }
$code=@'
from pathlib import Path
import struct
def b(v,n=4):return v.to_bytes(n,"big")
def mpls(items):
    parts=b"\0\0"+b(len(items),2)+b(0,2)
    for i,ms in items:
        item=("%05d"%i).encode()+b"M2TS"+b(1,2)+b"\0"+b(0)+b(ms*45)+bytes(12)+b(14,2)+bytes(14)
        parts+=b(len(item),2)+item
    return b"MPLS0200"+b(64)+bytes(52)+b(len(parts))+parts
p=Path("disco/BDMV/PLAYLIST")
(p/"00000.mpls").write_bytes(mpls([(1,5000)]))
(p/"00001.mpls").write_bytes(mpls([(1,5000),(2,4000)]))
'@
$code | & $Python -

    if($LASTEXITCODE -ne 0){throw "MPLS generation failed"}
} finally {Pop-Location}
Write-Output $env:PULSO_SAMPLES
if ($GenerateOnly) { return }
cargo test --release --locked -- --include-ignored --test-threads=1
if($LASTEXITCODE -ne 0){throw "Pulso tests failed"}
