AgentMindStudio {version} (portable)
====================================

AgentMindStudio (AMS) shows what your AI clients use (MCP servers, skills,
instructions and rules), compares it across clients, and changes the files it
has verified only after you reviewed a plan and confirmed it. Every change has
a snapshot you can restore from the Activity screen.

Start
-----
Run ams.exe. There is no installer and nothing is written to the registry.
AMS refuses to run as administrator: start it from a normal session.

The build is not code-signed. Windows may show an "Unknown publisher" prompt
the first time you start it. The GitHub release publishes ams.exe on its own with a
.sha256 file holding its SHA-256 hash; this zip holds no checksum file.

AMS needs Windows 11 x64. The C runtime is linked into ams.exe, so no Visual
C++ redistributable is needed.

Where AMS keeps its data
------------------------
Database, snapshots and logs live in %LOCALAPPDATA%\AgentMindStudio. AMS
starts read-only on every launch; switching to Standard mode is a setting.
Nothing is written next to ams.exe.

Version 0.3.0 adds a setup file: export MCP servers to one .amssetup.json file and
import it again through reviewed Add plans (see RELEASE-NOTES.txt).

Remove AMS
----------
1. Close AgentMindStudio.
2. Delete the folder this file is in.
3. Delete %LOCALAPPDATA%\AgentMindStudio if you also want its database,
   snapshots and logs removed.
Your client configuration files are never touched by removing AMS.

What is in this folder
----------------------
ams.exe                   the application
LICENSE                   the AgentMindStudio licence (Apache-2.0)
LICENSES\                 the Slint Royalty-free License 2.0 text
THIRD-PARTY-NOTICES.txt   every third-party component and its licence
README.txt                this file
RELEASE-NOTES.txt         what this build is, and its known limitations

Command line
------------
ams.exe --version         prints the version and exits
ams.exe --help            prints the options and exits

Checks without a window (for scripts) use these variables:
AMS_NO_WINDOW=1           run without a window and exit 0 after the checks
AMS_DATA_DIR=<folder>     keep the database and logs in this folder
AMS_INSTANCE_KEY=<name>   run beside another copy under a separate name
