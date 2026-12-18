@echo off
rem Builds the engine (KenzanRecomp.exe) natively on Windows -- the counterpart of build_windows.sh's
rem "engine" step, which cross-builds it from Linux. The game modules (KenzanGame*.dll) are not
rem built here: a release reuses those of the upstream release with the same version.
rem
rem Needs: Visual Studio 2022+ with the C++ workload (its Windows SDK, CMake and Ninja), LLVM
rem (clang-cl, lld-link; PORT_LLVM or C:\Program Files\LLVM), Python 3, git. Dependencies live in
rem work\win (gitignored), as in build_windows.sh:
rem   vulkan-headers\  git clone --branch v1.4.371 https://github.com/KhronosGroup/Vulkan-Headers
rem   glslang-src\     git clone --branch 16.7.0 https://github.com/KhronosGroup/glslang
rem                    + python update_glslang_sources.py (the SPIRV-Tools it expects)
rem   sdl2\SDL2-2.32.10\  SDL2-devel-2.32.10-VC.zip;  sdl2-inc\SDL2\ = its include\ folder
rem
rem   packaging\windows\build_native.cmd [glslang] [engine]     (default: both)
setlocal enableextensions
set "D=%~dp0..\.."
for %%i in ("%D%") do set "D=%%~fi"
set "WIN=%D%\work\win"
if not defined PORT_LLVM set "PORT_LLVM=C:\Program Files\LLVM"
set "STEPS=%*"
if "%STEPS%"=="" set "STEPS=glslang engine"

rem (no "if ( ... )" block here: the ")" of "%ProgramFiles(x86)%" would close it)
if defined VSCMD_VER goto vs_ready
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
for /f "usebackq delims=" %%v in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VS=%%v"
if not defined VS (echo Visual Studio with the C++ workload not found & exit /b 1)
call "%VS%\VC\Auxiliary\Build\vcvars64.bat" >nul || (echo vcvars64.bat failed & exit /b 1)
:vs_ready
set "PATH=%PORT_LLVM%\bin;%PATH%"
set CLANGCL=-DCMAKE_C_COMPILER=clang-cl -DCMAKE_CXX_COMPILER=clang-cl -DCMAKE_LINKER=lld-link -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded

echo %STEPS% | findstr /i "glslang" >nul && (
  echo == glslang ^(static runtime, with SPIRV-Tools^)
  cmake -S "%WIN%\glslang-src" -B "%WIN%\build-glslang" -G Ninja -DCMAKE_BUILD_TYPE=Release %CLANGCL% ^
    -DCMAKE_INSTALL_PREFIX="%WIN%\glslang-install" -DENABLE_OPT=ON -DGLSLANG_TESTS=OFF ^
    -DGLSLANG_ENABLE_INSTALL=ON -DBUILD_SHARED_LIBS=OFF -DENABLE_GLSLANG_BINARIES=OFF ^
    -DSPIRV_SKIP_TESTS=ON -DSPIRV_SKIP_EXECUTABLES=ON > "%WIN%\glslang-cfg.log" 2>&1 || (type "%WIN%\glslang-cfg.log" & exit /b 1)
  ninja -C "%WIN%\build-glslang" install > "%WIN%\glslang-build.log" 2>&1 || (findstr /i "error FAILED" "%WIN%\glslang-build.log" & exit /b 1)
)

echo %STEPS% | findstr /i "engine" >nul && (
  echo == engine
  cmake -S "%D%\port" -B "%WIN%\build-engine" -G Ninja -DCMAKE_BUILD_TYPE=Release %CLANGCL% ^
    -DPS3RECOMP_DIR="%D%\engine" -DPS3RECOMP_RSX_VULKAN=ON -DPS3RECOMP_BUILD_TESTS=OFF ^
    -DPS3RECOMP_RL_ACHIEVEMENTS=OFF -DPS3RECOMP_VULKAN_INCLUDE_DIR="%WIN%\vulkan-headers\include" ^
    -DPS3RECOMP_SDL2_INCLUDE_PARENT="%WIN%\sdl2-inc" -DSDL2_DIR="%WIN%\sdl2\SDL2-2.32.10\cmake" ^
    -Dglslang_DIR="%WIN%\glslang-install\lib\cmake\glslang" -DCMAKE_PREFIX_PATH="%WIN%\glslang-install" ^
    -DPS3RECOMP_REQUIRE_GUEST_PROGRAMS=ON ^
    "-DCMAKE_C_FLAGS_RELEASE=/O2 /Ob2 /DNDEBUG /Z7" "-DCMAKE_CXX_FLAGS_RELEASE=/O2 /Ob2 /DNDEBUG" ^
    "-DCMAKE_EXE_LINKER_FLAGS_RELEASE=/INCREMENTAL:NO /DEBUG /OPT:REF /OPT:ICF" > "%WIN%\engine-cfg.log" 2>&1 || (type "%WIN%\engine-cfg.log" & exit /b 1)
  ninja -C "%WIN%\build-engine" KenzanRecomp > "%WIN%\engine-build.log" 2>&1 || (findstr /i "error FAILED" "%WIN%\engine-build.log" & exit /b 1)
  echo built "%WIN%\build-engine\KenzanRecomp.exe"
)
exit /b 0
