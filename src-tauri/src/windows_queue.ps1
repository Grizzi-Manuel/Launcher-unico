$ErrorActionPreference='Stop'
[Windows.ApplicationModel.Store.Preview.InstallControl.AppInstallManager,Windows.ApplicationModel.Store.Preview.InstallControl,ContentType=WindowsRuntime] | Out-Null
$mgr=New-Object Windows.ApplicationModel.Store.Preview.InstallControl.AppInstallManager
$list=$mgr.AppInstallItems
if ($null -eq $list){throw 'Store non disponibile'}
$items=@(
foreach($item in $list){
  $s=$item.GetCurrentStatus()
  if($null -eq $s){throw 'Stato non disponibile'}
  if([string]$s.InstallState -ne 'Completed'){
    [pscustomobject]@{title=$item.PackageFamilyName;status='Store Windows';current=$s.BytesDownloaded;total=$s.DownloadSizeInBytes}
  }
}
foreach($entry in (Get-DeliveryOptimizationStatus)){
  if([string]$entry.Status -notin @('Caching','Complete','Cached')){
    [pscustomobject]@{title='Trasferimento di Windows';status=[string]$entry.Status;current=[uint64]$entry.TotalBytesDownloaded;total=[uint64]$entry.FileSize}
  }
}
foreach($p in (Get-AppxPackage)){
 if($p.IsPartiallyStaged -or [string]$p.Status -match 'DeploymentInProgress|Servicing|Staging'){
   [pscustomobject]@{title=$p.Name;status='Installazione Windows';current=0;total=0}
 }
}
)
ConvertTo-Json -Compress -InputObject $items
