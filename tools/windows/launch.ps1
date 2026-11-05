# Starts SoundCraft in the interactive session with isolated settings and a control port, records its PID.
$env:SOUNDCRAFT_NO_PREFS = '1'
$p = Start-Process -FilePath 'C:\Program Files\SoundCraft\soundcraft.exe' -ArgumentList '--control','7981' -PassThru
$p.Id | Out-File -Encoding ascii "$env:LOCALAPPDATA\Temp\gt\sc.pid"
