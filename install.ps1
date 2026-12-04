# Installs Beautiful Disk on Windows and opens it. In PowerShell:
#   irm https://raw.githubusercontent.com/vkpdeveloper/beautifuldisk/main/install.ps1 | iex
# The app goes in %LOCALAPPDATA%\Programs\Beautiful Disk for this user, with
# a Start menu entry. Running it again updates in place and reopens the app.
# With BEAUTIFULDISK_ZIP set to a zip you already have, like one from a CI
# run, it installs that instead of the latest release.

# A function, so its settings stay out of the PowerShell session that runs
# it, and returning never closes that window.
function Install-BeautifulDisk {
    $ErrorActionPreference = 'Stop'
    # Windows PowerShell's progress bar slows downloads to a crawl.
    $ProgressPreference = 'SilentlyContinue'
    # Older Windows PowerShell may not offer TLS 1.2, which GitHub needs.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    # The machine's own processor. PowerShell running emulated on Arm
    # reports x64 in its own environment.
    $cpu = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment').PROCESSOR_ARCHITECTURE
    $arch = switch ($cpu) {
        'AMD64' { 'x86_64' }
        'ARM64' { 'aarch64' }
    }
    if (-not $arch) {
        Write-Host 'Beautiful Disk runs on 64-bit Windows, on x64 or Arm.' -ForegroundColor Red
        return
    }

    $dir = Join-Path $env:LOCALAPPDATA 'Programs\Beautiful Disk'
    $exe = Join-Path $dir 'beautifuldisk.exe'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
    New-Item -ItemType Directory $tmp | Out-Null
    try {
        $zip = Join-Path $tmp 'beautifuldisk.zip'
        if ($env:BEAUTIFULDISK_ZIP) {
            Copy-Item $env:BEAUTIFULDISK_ZIP $zip
        } else {
            Write-Host 'Downloading Beautiful Disk...'
            $url = "https://github.com/vkpdeveloper/beautifuldisk/releases/latest/download/beautiful-disk-windows-$arch.zip"
            Invoke-WebRequest -UseBasicParsing $url -OutFile $zip
        }
        Expand-Archive $zip $tmp
        if (-not (Test-Path (Join-Path $tmp 'beautifuldisk.exe'))) {
            Write-Host "The download didn't hold the app." -ForegroundColor Red
            return
        }

        # A running copy holds its exe open, so it stops first.
        $running = Get-Process beautifuldisk -ErrorAction SilentlyContinue
        if ($running) {
            $running | Stop-Process -Force
            $running | Wait-Process -Timeout 5 -ErrorAction SilentlyContinue
        }
        New-Item -ItemType Directory -Force $dir | Out-Null
        # Windows PowerShell's Move-Item won't replace a file, and Windows
        # won't delete a running exe but will move one. The old copy goes to
        # the temp folder, deleted below once nothing holds it.
        if (Test-Path $exe) {
            Move-Item $exe (Join-Path $tmp 'old.exe')
        }
        Move-Item (Join-Path $tmp 'beautifuldisk.exe') $exe

        $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut(
            (Join-Path ([Environment]::GetFolderPath('Programs')) 'Beautiful Disk.lnk'))
        $shortcut.TargetPath = $exe
        $shortcut.WorkingDirectory = $dir
        $shortcut.Save()

        Write-Host "Installed in $dir. Opening Beautiful Disk..."
        Start-Process $exe
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }
}

Install-BeautifulDisk
