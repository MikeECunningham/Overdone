#!/usr/bin/env bash
# Build only the portable Windows x64 dependencies. Run on Linux with
# CMake, Ninja, git, curl and the POSIX variant of MinGW-w64 on PATH.
set -euo pipefail
output=$(realpath -m "${1:?Pass a new runtime directory}")
mkdir "$output"
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
cd "$stage"

fetch() {
    local repo=$1 tag=$2 rev=$3 dir=$4
    git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$tag" "https://github.com/$repo.git" "$dir"
    test "$(git -C "$dir" rev-parse HEAD)" = "$rev"
}
notice() {
    curl --proto '=https' -fsS --retry 3 "https://raw.githubusercontent.com/$1/LICENSE" -o "$output/$2.txt"
    echo "$3  $output/$2.txt" | sha256sum -c -
}
compile() {
    local name=$1
    shift
    cmake -S "$name" -B "build-$name" -G Ninja -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DCMAKE_SYSTEM_NAME=Windows \
        -DCMAKE_C_COMPILER=x86_64-w64-mingw32-gcc -DCMAKE_CXX_COMPILER=x86_64-w64-mingw32-g++ \
        -DCMAKE_RC_COMPILER=x86_64-w64-mingw32-windres -DBUILD_SHARED_LIBS=ON \
        -DCMAKE_PREFIX_PATH="$stage/prefix" -DCMAKE_INSTALL_PREFIX="$stage/prefix" \
        -DCMAKE_SHARED_LINKER_FLAGS="-static-libgcc" "$@"
    cmake --build "build-$name" --parallel "${JOBS:-4}"
}

fetch xiph/ogg v1.3.6 be05b13e98b048f0b5a0f5fa8ce514d56db5f822 ogg
fetch xiph/vorbis v1.3.7 0657aee69dec8508a0011f47f3b69d7538e9d262 vorbis
fetch madler/zlib v1.3.2 da607da739fa6047df13e66a2af6b8bec7c2a498 zlib
fetch KhronosGroup/glslang 16.2.0 f0bd0257c308b9a26562c1a30c4748a0219cc951 glslang
fetch kcat/openal-soft openal-soft-1.18.2 ce6076091bac3c00cd10803916e8911495580bd0 openal
git -C openal archive --format=tar.gz --prefix=openal-soft-1.18.2/ HEAD > "$output/openal-soft-1.18.2.tar.gz"
notice openssl/openssl/OpenSSL_1_1_1m OpenSSL c32913b33252e71190af2066f08115c69bc9fddadf3bf29296e20c835389841c
notice protocolbuffers/protobuf/v3.5.1 Protobuf af67c58de2e18677a0b8cb5fffbe2232aabb8eb2930e8cd684769cef3d74a262
notice ValveSoftware/GameNetworkingSockets/v1.4.0 GameNetworkingSockets 6fedd796d51d7f996e0b3dc7c1c9f6a67603bec7a2cfb9f418e0c6607a1ca647

# GNU ld doesn't accept MSVC's empty LIBRARY line. Keep all exports.
sed -i '/^LIBRARY\s*$/d' vorbis/win32/*.def
for name in ogg vorbis zlib; do
    compile "$name" -DBUILD_TESTING=OFF -DINSTALL_DOCS=OFF -DZLIB_BUILD_TESTING=OFF -DZLIB_BUILD_EXAMPLES=OFF
    cmake --install "build-$name"
done
# Use the import names expected by the game and the codec DLLs.
cp prefix/bin/libogg.dll "$output/ogg.dll"
cp prefix/bin/libvorbis{,file}.dll "$output/"
cp prefix/bin/libz.dll "$output/zlib.dll"
cp ogg/COPYING "$output/libogg.txt"
cp vorbis/COPYING "$output/libvorbis.txt"
cp zlib/LICENSE "$output/zlib.txt"

compile glslang -DGLSLANG_TESTS=OFF -DENABLE_HLSL=OFF -DENABLE_OPT=OFF \
    -DENABLE_GLSLANG_BINARIES=OFF -DGLSLANG_ENABLE_INSTALL=OFF -DCMAKE_SHARED_LIBRARY_PREFIX= \
    -DCMAKE_SHARED_LINKER_FLAGS="-static -static-libgcc -static-libstdc++"
cp build-glslang/glslang/glslang.dll "$output/"
cp build-glslang/glslang/libglslang-default-resource-limits.dll "$output/glslang-default-resource-limits.dll"
cp glslang/LICENSE.txt "$output/glslang-copyright.txt"
docs="${MINGW_DOCS:-/usr/share/doc}"
cp "$docs/mingw-w64-common/copyright" "$output/MinGW-w64.txt"
cp "$docs/gcc-mingw-w64-base/copyright" "$output/GCC-runtime.txt"
for dll in "$output"/*.dll; do
    x86_64-w64-mingw32-strip --strip-unneeded "$dll"
done
