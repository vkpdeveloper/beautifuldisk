; The Windows setup, Beautiful-Disk-Setup.exe. One setup holds both exes
; and installs the one for the PC's processor. The release workflow builds
; it from the two release zips, unpacked into dist\x86_64 and dist\aarch64:
;   iscc /DVersion=0.4.0 installer.iss
; It installs for the current user, in the same folder and with the same
; Start menu entry as install.ps1, so either one updates the other's copy.

#ifndef Version
  #error Pass the version: iscc /DVersion=x.y.z installer.iss
#endif

[Setup]
; Never change this: Windows knows an installed copy by it.
AppId={{C8738E6B-25D9-427C-AE33-AE95F0CA7BE4}
AppName=Beautiful Disk
AppVersion={#Version}
AppPublisher=vkpdeveloper
AppPublisherURL=https://github.com/vkpdeveloper/beautifuldisk
; No admin prompt. {autopf} is then %LOCALAPPDATA%\Programs.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Beautiful Disk
DisableDirPage=yes
DisableProgramGroupPage=yes
; Windows 11 on Arm counts as x64 compatible.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=dist
OutputBaseFilename=Beautiful-Disk-Setup
SetupIconFile=assets\icon\windows\icon.ico
UninstallDisplayIcon={app}\beautifuldisk.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; Installing over a running copy closes it first.
CloseApplications=force
RestartApplications=no

[Files]
Source: "dist\x86_64\beautifuldisk.exe"; DestDir: "{app}"; Check: not IsArm64; Flags: ignoreversion
Source: "dist\aarch64\beautifuldisk.exe"; DestDir: "{app}"; Check: IsArm64; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Beautiful Disk"; Filename: "{app}\beautifuldisk.exe"

[Registry]
; The app adds this value when it is set to open at login. Nothing is
; written here: the flag only removes it on uninstall.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Beautiful Disk"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\beautifuldisk.exe"; Description: "Open Beautiful Disk"; Flags: postinstall nowait skipifsilent

[UninstallRun]
; It may be running in the tray.
Filename: "taskkill.exe"; Parameters: "/f /im beautifuldisk.exe"; Flags: runhidden; RunOnceId: "StopApp"
