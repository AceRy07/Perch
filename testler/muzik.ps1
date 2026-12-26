# Calisan bari dener. Fareyi oynatmaz; 1920 genislikte ana ekran ister. Calan muzik kisa sure durur.
$kok = Split-Path $PSScriptRoot
Add-Type -AssemblyName System.Drawing, System.Runtime.WindowsRuntime
Add-Type @"
using System; using System.Runtime.InteropServices;
public class M { [StructLayout(LayoutKind.Sequential)] public struct P{public int x,y;}
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l); [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(P p); [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t); }
"@
Add-Type @"
using System; using System.Runtime.InteropServices;
[ComImport,Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class DevEnum {}
[InterfaceType(ComInterfaceType.InterfaceIsIUnknown),Guid("A95664D2-9614-4F35-A746-DE8DB63617E6")] interface IEnum { int a(); [PreserveSig] int Def(int f,int r,out IDev d); }
[InterfaceType(ComInterfaceType.InterfaceIsIUnknown),Guid("D666063F-1587-4E43-81F1-B948E807363F")] interface IDev { [PreserveSig] int Activate(ref Guid i,int c,IntPtr p,[MarshalAs(UnmanagedType.IUnknown)] out object o); }
[InterfaceType(ComInterfaceType.InterfaceIsIUnknown),Guid("5CDF2C82-841E-4546-9722-0CF74078229A")] interface IEnd { int a(); int b(); int c(); int d(); int e(); int f(); [PreserveSig] int Get(out float v); }
[InterfaceType(ComInterfaceType.InterfaceIsIUnknown),Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F")] interface IMgr { int a(); int b(); [PreserveSig] int List(out ILst l); }
[InterfaceType(ComInterfaceType.InterfaceIsIUnknown),Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8")] interface ILst { [PreserveSig] int Count(out int n); [PreserveSig] int Item(int i,[MarshalAs(UnmanagedType.IUnknown)] out object o); }
[InterfaceType(ComInterfaceType.InterfaceIsIUnknown),Guid("bfb7ff88-7239-4fc9-8fa2-07c950be9c6d")] interface ICtl { int a(); int b(); int c(); int d(); int e(); int f(); int g(); int h(); int i(); int j(); int k(); [PreserveSig] int Pid(out uint p); }
[InterfaceType(ComInterfaceType.InterfaceIsIUnknown),Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8")] interface IVol { [PreserveSig] int Set(float v,IntPtr c); [PreserveSig] int Get(out float v); int c(); [PreserveSig] int Mute(out bool m); }
public class Ses { static object Ac(string g){ IDev d; ((IEnum)new DevEnum()).Def(0,1,out d); var i=new Guid(g); object o; d.Activate(ref i,23,IntPtr.Zero,out o); return o; }
public static float Genel(){ float v; ((IEnd)Ac("5CDF2C82-841E-4546-9722-0CF74078229A")).Get(out v); return v; }
// Her satir: islem numarasi, seviye, susturulmus mu
public static string[] Hepsi(){ ILst l; ((IMgr)Ac("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F")).List(out l); int n; l.Count(out n); var r=new string[n]; for(int i=0;i<n;i++){ object o; l.Item(i,out o); uint p; ((ICtl)o).Pid(out p); float v; ((IVol)o).Get(out v); bool m; ((IVol)o).Mute(out m); r[i]=p+" "+v.ToString("0.00",System.Globalization.CultureInfo.InvariantCulture)+" "+m; } return r; }
public static void Koy(uint pid,float v){ ILst l; ((IMgr)Ac("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F")).List(out l); int n; l.Count(out n); for(int i=0;i<n;i++){ object o; l.Item(i,out o); uint p; ((ICtl)o).Pid(out p); if(p==pid) ((IVol)o).Set(v,IntPtr.Zero); } } }
"@
$as=([System.WindowsRuntimeSystemExtensions].GetMethods() | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
$mt=[Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager,Windows.Media.Control,ContentType=WindowsRuntime]
$t=$as.MakeGenericMethod($mt).Invoke($null,@($mt::RequestAsync())); [void]$t.Wait(5000); $mgr=$t.Result
function Brave { $mgr.GetSessions() | ? SourceAppUserModelId -eq 'Brave' | select -First 1 }
function BS { $s=Brave; if($s){ "$($s.GetPlaybackInfo().PlaybackStatus)" } else {'yok'} }
[void][M]::SetProcessDPIAware(); $h=[M]::FindWindow('Perch','Perch'); $z=[IntPtr]::Zero
function Open { $q=New-Object M+P; $q.x=960; $q.y=150; [M]::WindowFromPoint($q) -eq $h }
function L($x,$y){ [IntPtr](($y -shl 16) -bor $x) }
function EnsureOpen { if(-not (Open)){ [void][M]::PostMessage($h,0x201,[IntPtr]1,(L 400 1)); [void][M]::PostMessage($h,0x202,$z,(L 400 1)); Start-Sleep -m 450 } }
function Click($x,$y){ EnsureOpen; [void][M]::PostMessage($h,0x201,[IntPtr]1,(L $x $y)); [void][M]::PostMessage($h,0x202,$z,(L $x $y)); Start-Sleep -m 1200 }
function Shot($n){ EnsureOpen; Start-Sleep -m 200; $b=New-Object Drawing.Bitmap 800,370; $g=[Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(560,0,0,0,$b.Size); $b.Save("$kok\target\goruntu\muzik-$n.png"); $g.Dispose(); $b.Dispose() }
function Fark($a,$b){ $x=[Drawing.Bitmap]::FromFile("$kok\target\goruntu\muzik-$a.png"); $y=[Drawing.Bitmap]::FromFile("$kok\target\goruntu\muzik-$b.png"); $n=0; for($i=45;$i -lt 350;$i+=2){ for($j=24;$j -lt 68;$j+=2){ if([math]::Abs($x.GetPixel($i,$j).G-$y.GetPixel($i,$j).G) -gt 90){$n++} } }; $x.Dispose(); $y.Dispose(); $n }
$ok=0; $bad=0; function T($ad,$sart,$bilgi){ if($sart){$script:ok++; "GECTI  $ad  [$bilgi]"}else{$script:bad++; "KALDI  $ad  [$bilgi]"} }
"bar calisiyor: $($h -ne $z), Brave: $(BS)"
if($h -eq $z){ exit }
# Kullanicinin calan muzigi test boyunca durur, sonunda ayni oynaticida devam eder.
$calan=@($mgr.GetSessions() | ? { "$($_.GetPlaybackInfo().PlaybackStatus)" -eq 'Playing' }); $calan | % { [void]$_.TryPauseAsync() }; if($calan){ Start-Sleep -m 1500; "test icin durdurulan: $($calan.SourceAppUserModelId -join ', ')" }
$null=[Windows.Media.Playback.MediaPlayer,Windows.Media.Playback,ContentType=WindowsRuntime]; $null=[Windows.Media.Playback.MediaPlaybackItem,Windows.Media.Playback,ContentType=WindowsRuntime]; $null=[Windows.Media.Core.MediaSource,Windows.Media.Core,ContentType=WindowsRuntime]
$n=8000*60; $e=[Text.Encoding]::ASCII; $files=@(); $list=New-Object Windows.Media.Playback.MediaPlaybackList
$add=[System.Collections.Generic.ICollection[Windows.Media.Playback.MediaPlaybackItem]].GetMethod('Add')
foreach($i in 1..3){ $f="$env:TEMP\perch-test$i.wav"; $files+=$f; $w=New-Object IO.BinaryWriter([IO.File]::Create($f)); $w.Write($e.GetBytes('RIFF'));$w.Write([int](36+$n));$w.Write($e.GetBytes('WAVEfmt '));$w.Write([int]16);$w.Write([int16]1);$w.Write([int16]1);$w.Write([int]8000);$w.Write([int]8000);$w.Write([int16]1);$w.Write([int16]8);$w.Write($e.GetBytes('data'));$w.Write([int]$n);$w.Write([byte[]](,[byte]128*$n));$w.Close()
 $it=New-Object Windows.Media.Playback.MediaPlaybackItem ([Windows.Media.Core.MediaSource]::CreateFromUri([Uri]$f)); $d=$it.GetDisplayProperties(); $d.Type='Music'; $d.MusicProperties.Title="Test $i"; $d.MusicProperties.Artist='Sessiz'; $it.ApplyDisplayProperties($d); [void]$add.Invoke($list.Items,[object[]]@($it.PSObject.BaseObject)) }
$pl=New-Object Windows.Media.Playback.MediaPlayer; $pl.Volume=0; $pl.Source=$list
function St { "$($pl.PlaybackSession.PlaybackState)" }; function Pos { [math]::Round($pl.PlaybackSession.Position.TotalSeconds,1) }; function No { [int]$list.CurrentItemIndex+1 }
try {
 $pl.Play(); Start-Sleep 2; if((St) -ne 'Playing'){ throw "Test listesi calmadi: $(St)" }; Shot '2test'
 if((BS) -eq 'Playing'){ 'Brave yeniden caliyor, test listesi denemesi birakildi' } else {
 Click 70 146; T 'Durdur' ((St) -eq 'Paused') "$(St) $(Pos)"
 Shot '3durdu'
 Click 70 146; T 'Ayni oynaticida devam et' ((St) -eq 'Playing') "$(St) $(Pos)"
 Click 102 146; T 'Sonraki sarki' ((No) -eq 2) "sarki $(No)"
 Click 102 146; T 'Sonraki sarki, ikinci kez' ((No) -eq 3) "sarki $(No)"
 Click 38 146; T 'Onceki sarki' ((No) -eq 2) "sarki $(No)"
 Click 230 106; $x=Pos; T 'Ileri sar, ortaya' ([math]::Abs($x-31) -lt 3) "$x sn"; Shot '4sarma'
 $genel=[Ses]::Genel(); $benim={ @([Ses]::Hepsi() | ? { $_ -like "$PID *" }) }; $baska={ (@([Ses]::Hepsi() | ? { $_ -notlike "$PID *" }) | sort) -join ';' }; $once=& $baska
 Click 317 146; $s1=& $benim; T 'Sarki sesi calan uygulamayi yariya indirdi' (@($s1 | ? { [math]::Abs([double]($_ -split ' ')[1]-0.5) -lt 0.05 }).Count -gt 0) ($s1 -join ' | ')
 T 'Bilgisayarin genel sesi degismedi' ([math]::Abs([Ses]::Genel()-$genel) -lt 0.001) "$genel -> $([Ses]::Genel())"
 T 'Diger uygulamalarin sesi degismedi' ((& $baska) -eq $once) "$(@($once -split ';').Count) kanal"; Shot '8ses'
 Click 216 146; $s2=& $benim; T 'Yalnizca calan uygulama susturuldu' (@($s2 | ? { $_ -like '*True' }).Count -gt 0 -and (& $baska) -eq $once) ($s2 -join ' | ')
 Click 216 146; T 'Susturma geri alindi' (@(& $benim | ? { $_ -like '*True' }).Count -eq 0) ((& $benim) -join ' | '); [Ses]::Koy($PID,1)
 $ay="$kok\ayarlar.txt"; $renkler='mavi','yesil','mor','pembe','turuncu','gokkusagi'
 $eski=if(Test-Path $ay){(((Get-Content $ay) -match '^renk=')[0] -replace 'renk=','').Trim()}else{'mavi'}
 Click 765 30; T 'Renk degisti ve kaydedildi' ((Get-Content $ay) -contains 'renk=gokkusagi') (Get-Content $ay); Shot '6gokkusagi'
 $pr=Get-Process perch | sort WorkingSet64 | select -Last 1; $ms=0; $sure=0
 foreach($k in 1..8){ EnsureOpen; Start-Sleep -m 300; if(-not (Open)){continue}; $pr.Refresh(); $c=$pr.TotalProcessorTime.TotalMilliseconds; $sw=[Diagnostics.Stopwatch]::StartNew(); Start-Sleep -m 1200; if(Open){ $pr.Refresh(); $ms+=$pr.TotalProcessorTime.TotalMilliseconds-$c; $sure+=$sw.ElapsedMilliseconds } }
 if($sure -gt 4000){ $yuk=[math]::Round($ms/$sure/[Environment]::ProcessorCount*100,2); T 'Dalga oynarken islemci %2 alti' ($yuk -lt 2) "%$yuk, $([math]::Round($sure/1000,1)) sn acik panel, RAM $([math]::Round($pr.WorkingSet64/1MB,1)) MB" } else { T 'Dalga oynarken islemci olculemedi' $false "panel yalnizca $sure ms acik kaldi" }
 Shot '7dalga'
 Click (665+20*[array]::IndexOf($renkler,$eski)) 30; T 'Eski renge donus' ((Get-Content $ay) -contains "renk=$eski") (Get-Content $ay)
 $n=@($mgr.GetSessions()).Count
 if($n -gt 1){ Shot '9once'; EnsureOpen; $yer={param($m,$x) [void][M]::PostMessage($h,$m,[IntPtr]1,(L $x 50))}; foreach($yon in @(300,120),@(120,300)){ EnsureOpen; & $yer 0x201 $yon[0]; 1..6 | % { & $yer 0x200 ([int]($yon[0]+($yon[1]-$yon[0])*$_/6)); Start-Sleep -m 25 }; & $yer 0x202 $yon[1]; Start-Sleep -m 900; if($yon[0] -eq 300){ Shot '9kaydi' } else { Shot '9dondu' } }
  T 'Kaydirinca diger oynaticiya gecti' ((Fark '9once' '9kaydi') -gt 40) "$n oynatici, $(Fark '9once' '9kaydi') farkli nokta"; T 'Geri kaydirinca dondu' ((Fark '9once' '9dondu') -lt 15) "$(Fark '9once' '9dondu') farkli nokta"
  Click 70 146; T 'Kaydirdiktan sonra dugme dogru oynaticida' ((St) -eq 'Paused') (St); Click 70 146 } else { 'Tek oynatici acik, kaydirma denenmedi' }
 Click 120 106; $x=Pos; T 'Geri sar, basa yakin' ($x -lt 9) "$x sn" }
} finally { $pl.Pause(); $pl.Dispose(); Start-Sleep 1; $files | % { Remove-Item $_ -ErrorAction SilentlyContinue } }
Shot '5donus'
if($calan){ $calan | % { [void]$_.TryPlayAsync() }; Start-Sleep -m 1500; "yeniden calan: $($calan | % { $_.GetPlaybackInfo().PlaybackStatus })" }
if(Open){ [void][M]::PostMessage($h,0x312,[IntPtr]1,$z) }
if((BS) -ne 'yok'){ $n=Fark '2test' '5donus'; T 'Yeni calan oynaticiya kendiliginden gecis' ($n -gt 40) "$n farkli nokta" }
"SONUC: $ok gecti, $bad kaldi. Brave: $(BS). Bar RAM: $([math]::Round((Get-Process perch | measure WorkingSet64 -Maximum).Maximum/1MB,1)) MB"
$o=New-Object Drawing.Bitmap 1610,1130; $g=[Drawing.Graphics]::FromImage($o); $i=0; foreach($s in '1brave','2test','3durdu','4sarma','8ses','6gokkusagi'){ $f="$kok\target\goruntu\muzik-$s.png"; if((Test-Path $f) -and (Get-Item $f).LastWriteTime -gt (Get-Date).AddMinutes(-2)){ $b=[Drawing.Bitmap]::FromFile($f); $g.DrawImage($b,(($i%2)*810),([math]::Floor($i/2)*380),800,370); $b.Dispose() }; $i++ }; $o.Save("$kok\target\goruntu\muzik.png")