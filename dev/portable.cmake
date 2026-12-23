# Compile whisper.cpp for any x86-64 CPU with AVX2 (2013 and later) instead of the
# build machine's own. The build script forwards only CMAKE_* and WHISPER_*
# variables, so packagers set CMAKE_PROJECT_ggml_INCLUDE to this file's full path.
set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
foreach(opt SSE42 AVX AVX2 BMI2 FMA F16C)
  set(GGML_${opt} ON CACHE BOOL "" FORCE)
endforeach()
