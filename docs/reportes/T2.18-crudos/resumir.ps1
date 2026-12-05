# Resume un muestreo de T2.18 por paso (maximos/minimos por marca). Uso: resumir.ps1 <csv>
param([string]$Csv)
$f=@{}; foreach($r in (Import-Csv $Csv)){ $k=(($r.marca -split ' ')[0..1] -join ' ').Trim(); if(-not $k){$k='(sin marca)'}
  if(-not $f.ContainsKey($k)){ $f[$k]=@{n=0;priv=0;ws=0;comp=0;disp=1e9;pf=0;libre=1e9;orden=$f.Count} }
  $x=$f[$k]; $x.n++
  $x.priv=[math]::Max($x.priv,[int]$r.priv_mb); $x.ws=[math]::Max($x.ws,[int]$r.ws_mb); $x.comp=[math]::Max($x.comp,[int]$r.comprometido_mb)
  $x.disp=[math]::Min($x.disp,[int]$r.disponible_mb); $x.pf=[math]::Max($x.pf,[double]($r.pf_uso_pct -replace ',','.')); $x.libre=[math]::Min($x.libre,[double]($r.c_libre_gb -replace ',','.')) }
$f.GetEnumerator() | sort { $_.Value.orden } | % { [pscustomobject]@{paso=$_.Key; muestras=$_.Value.n; privado_max_mb=$_.Value.priv; ws_max_mb=$_.Value.ws; comprometido_max_mb=$_.Value.comp; disponible_min_mb=$_.Value.disp; pf_uso_max_pct=$_.Value.pf; c_libre_min_gb=$_.Value.libre} }
