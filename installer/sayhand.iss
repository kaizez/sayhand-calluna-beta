; Inno Setup 6. Built by .github/workflows/windows-installer.yml, or after `cargo build --release` with:
;   ISCC.exe /DAppVersion=0.3.0 installer\sayhand.iss
; THIRD-PARTY-LICENSES.txt has to be in the folder of the repository (see tools/third_party.py).
#ifndef AppVersion
  #error Pass the version with /DAppVersion=x.y.z
#endif

[Setup]
AppId={{7C0E7B52-3F5B-4E0B-9B57-6E0D7A9C2F41}
AppName=SayHand
AppVersion={#AppVersion}
; for this user only, and in a folder that can be written to: settings, prompts and logs are kept beside the program
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\SayHand
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
; the one the program holds while it runs
AppMutex=Local\SayHand
UninstallDisplayIcon={app}\sayhand.exe
LicenseFile=..\LICENSE
SetupIconFile=..\assets\icon.ico
OutputDir=..\target\installer
OutputBaseFilename=SayHand-{#AppVersion}-x64-setup

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\sayhand.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\terminal.exe"; DestDir: "{app}"; DestName: "sayhand.com"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"
Source: "..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\SayHand"; Filename: "{app}\sayhand.exe"
Name: "{autodesktop}\SayHand"; Filename: "{app}\sayhand.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\sayhand.exe"; Description: "{cm:LaunchProgram,SayHand}"; Flags: nowait postinstall skipifsilent
