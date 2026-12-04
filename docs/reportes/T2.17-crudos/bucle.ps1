param([int]$n=8)
$t='D:\dev\tmp\t217'; $d='D:\dev\cargo-target\release\dei.exe'; $c="$t\crudos"
$rel=Start-Process "$t\dei-relay-arreglado.exe" -ArgumentList 'relay','--escuchar','/ip4/127.0.0.1/tcp/4201','--clave',"$t\relay.key" -RedirectStandardError "$c\relay.err" -RedirectStandardOutput "$c\relay.out" -WindowStyle Hidden -PassThru
Start-Sleep 3
$rl='/ip4/127.0.0.1/tcp/4201/p2p/12D3KooWK49aUDcNgSLBNEnHcJBUNUsCHPeP4kZBDgjaVVz9gGma'
$nod=Start-Process $d -ArgumentList 'nodo','--relay',$rl,'--clave',"$t\nodo.key",'--solo-relay' -RedirectStandardError "$c\nodo.err" -RedirectStandardOutput "$c\nodo.out" -WindowStyle Hidden -PassThru
Start-Sleep 6
"n,t_health_s,estado,relay_vivo,nodo_vivo" | Out-File "$c\reinicios.csv" -Encoding ascii
for($i=1;$i -le $n;$i++){
  $sw=[Diagnostics.Stopwatch]::StartNew()
  $p=Start-Process $d -ArgumentList 'red','servir','--plan',"$t\plan.toml",'--escuchar','127.0.0.1:4202','--clave',"$t\coord.key",'--solo-relay','--espera-caida','5' -RedirectStandardError "$c\servir$i.err" -RedirectStandardOutput "$c\servir$i.out" -WindowStyle Hidden -PassThru
  $ok=$false
  while($sw.Elapsed.TotalSeconds -lt 15 -and -not $p.HasExited){
    try{ $r=Invoke-WebRequest http://127.0.0.1:4202/health -UseBasicParsing -TimeoutSec 2; if($r.StatusCode -eq 200){$ok=$true;break} }catch{}
    Start-Sleep -Milliseconds 500 }
  $est= if($ok){'ok'}elseif($p.HasExited){'salio'}else{'timeout'}
  $rel.Refresh(); $nod.Refresh()
  "$i,$([math]::Round($sw.Elapsed.TotalSeconds,1)),$est,$(-not $rel.HasExited),$(-not $nod.HasExited)" | Out-File "$c\reinicios.csv" -Append -Encoding ascii
  if(-not $p.HasExited){ taskkill /F /PID $p.Id | Out-Null }
  Start-Sleep 3
}
foreach($x in $nod,$rel){ if(-not $x.HasExited){ Stop-Process -Id $x.Id -Force } }
"fin" | Out-File "$c\fin.txt"
