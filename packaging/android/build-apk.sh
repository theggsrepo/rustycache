#!/usr/bin/env bash
# Builds the Android APK (release, signed) from scratch without Gradle:
#
#   Rust cdylib (cargo)  ->  librustycache.so
#   Java bridge + AIDL   ->  classes.dex (via aidl + javac + d8)
#   Shizuku API jars     ->  fetched from Maven Central (cached)
#   resources + manifest ->  aapt2 link
#   zipalign (16 KB)     ->  apksigner
#
# Requirements:
#   - Rust with the Android target: `rustup target add aarch64-linux-android`
#   - Android SDK with build-tools 34+ (aapt2, aidl, d8, zipalign, apksigner)
#     and platforms;android-34, plus an NDK (r27+ recommended)
#   - JDK 17 (javac / keytool)
#   - zip, unzip, curl
#
# Environment:
#   ANDROID_HOME                  Android SDK root (required)
#   ANDROID_NDK_HOME              NDK directory (defaults to the newest under $ANDROID_HOME/ndk)
#   ANDROID_TARGET                Rust target triple (default: aarch64-linux-android)
#   ANDROID_KEYSTORE              signing keystore (default: ~/.android/debug.keystore)
#   ANDROID_KEYSTORE_PASSWORD     keystore password (default: android)
set -euo pipefail
cd "$(dirname "$0")/../.."

: "${ANDROID_HOME:?set ANDROID_HOME to your Android SDK}"
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  ANDROID_NDK_HOME="$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -n 1 || true)"
fi
[ -n "${ANDROID_NDK_HOME:-}" ] || { echo "Android NDK not found under $ANDROID_HOME/ndk" >&2; exit 1; }
export ANDROID_NDK_HOME

BUILD_TOOLS="$(ls -d "$ANDROID_HOME"/build-tools/* 2>/dev/null | sort -V | tail -n 1 || true)"
ANDROID_JAR="$(ls -d "$ANDROID_HOME"/platforms/android-*/android.jar 2>/dev/null | sort -V | tail -n 1 || true)"
[ -x "${BUILD_TOOLS:-}/aapt2" ] || { echo "Android build-tools not found under $ANDROID_HOME/build-tools" >&2; exit 1; }
[ -f "${ANDROID_JAR:-}" ] || { echo "Android platform android.jar not found under $ANDROID_HOME/platforms" >&2; exit 1; }

TARGET="${ANDROID_TARGET:-aarch64-linux-android}"
API_LEVEL="${ANDROID_API_LEVEL:-24}"
case "$TARGET" in
  aarch64-linux-android) ABI_DIR="arm64-v8a"; ABI="arm64"; CLANG_TRIPLE="aarch64-linux-android${API_LEVEL}" ;;
  x86_64-linux-android)  ABI_DIR="x86_64";    ABI="x86_64"; CLANG_TRIPLE="x86_64-linux-android${API_LEVEL}" ;;
  *) echo "Unsupported ANDROID_TARGET: $TARGET" >&2; exit 1 ;;
esac

BUILD_DIR="target/android-build"
mkdir -p "$BUILD_DIR"

# ---------------------------------------------------------------------------
# 1) Rust library -> target/<triple>/release/librustycache.so
# ---------------------------------------------------------------------------
TOOLCHAIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
[ -x "$TOOLCHAIN/clang" ] || { echo "NDK clang not found in $TOOLCHAIN" >&2; exit 1; }
TARGET_ENV="$(echo "$TARGET" | tr 'a-z-' 'A-Z_')"
# 16 KB ELF segment alignment, required on Android 15+ devices with 16 KB pages.
RUSTFLAGS="-C link-arg=--target=${CLANG_TRIPLE} -C link-arg=-Wl,-z,max-page-size=16384"
# Target env vars contain '-', which `export` rejects; pass them via `env`.
env \
  "CC_${TARGET}=$TOOLCHAIN/clang" \
  "CFLAGS_${TARGET}=--target=${CLANG_TRIPLE}" \
  "CXX_${TARGET}=$TOOLCHAIN/clang++" \
  "CXXFLAGS_${TARGET}=--target=${CLANG_TRIPLE}" \
  "AR_${TARGET}=$TOOLCHAIN/llvm-ar" \
  "CARGO_TARGET_${TARGET_ENV}_LINKER=$TOOLCHAIN/clang" \
  "CARGO_TARGET_${TARGET_ENV}_AR=$TOOLCHAIN/llvm-ar" \
  "RUSTFLAGS=$RUSTFLAGS" \
  cargo build --release --lib --target "$TARGET"
SO="target/$TARGET/release/librustycache.so"
[ -f "$SO" ] || { echo "Library not found: $SO" >&2; exit 1; }

# ---------------------------------------------------------------------------
# 2) Shizuku API jars (Maven Central, cached) + Java bridge -> classes.dex
# ---------------------------------------------------------------------------
LIBDIR="$BUILD_DIR/shizuku-libs"
mkdir -p "$LIBDIR"
for a in api provider aidl shared; do
  if [ ! -f "$LIBDIR/$a.jar" ]; then
    curl -fsSL -o "$LIBDIR/$a.aar" \
      "https://repo1.maven.org/maven2/dev/rikka/shizuku/$a/13.1.5/$a-13.1.5.aar"
    rm -rf "$LIBDIR/$a-tmp"
    unzip -q -o "$LIBDIR/$a.aar" classes.jar -d "$LIBDIR/$a-tmp"
    mv "$LIBDIR/$a-tmp/classes.jar" "$LIBDIR/$a.jar"
  fi
done
SHIZUKU_CP="$LIBDIR/api.jar:$LIBDIR/provider.jar:$LIBDIR/aidl.jar:$LIBDIR/shared.jar"

JAVA_GEN="$BUILD_DIR/java-gen"
JAVA_CLS="$BUILD_DIR/java-classes"
DEX_DIR="$BUILD_DIR/dex"
rm -rf "$JAVA_GEN" "$JAVA_CLS" "$DEX_DIR"
mkdir -p "$JAVA_GEN" "$JAVA_CLS" "$DEX_DIR"

"$BUILD_TOOLS/aidl" -I packaging/android/aidl -o "$JAVA_GEN" \
  packaging/android/aidl/com/theggsrepo/rustycache/IUserService.aidl

# javac: compile generated AIDL + the Shizuku bridge against android.jar + Shizuku jars.
find "$JAVA_GEN" packaging/android/java -name '*.java' > "$BUILD_DIR/java-sources.txt"
javac -source 8 -target 8 -Xlint:-options -encoding UTF-8 \
  -bootclasspath "$ANDROID_JAR" -cp "$SHIZUKU_CP" -d "$JAVA_CLS" @"$BUILD_DIR/java-sources.txt"

# d8: dex our classes together with the Shizuku API classes.
find "$JAVA_CLS" -name '*.class' > "$BUILD_DIR/java-classes.txt"
"$BUILD_TOOLS/d8" --release --min-api "$API_LEVEL" --lib "$ANDROID_JAR" \
  --classpath "$LIBDIR/api.jar" --classpath "$LIBDIR/provider.jar" \
  --classpath "$LIBDIR/aidl.jar" --classpath "$LIBDIR/shared.jar" \
  --output "$DEX_DIR" @"$BUILD_DIR/java-classes.txt" \
  "$LIBDIR/api.jar" "$LIBDIR/provider.jar" "$LIBDIR/aidl.jar" "$LIBDIR/shared.jar"
[ -f "$DEX_DIR/classes.dex" ] || { echo "d8 did not produce classes.dex" >&2; exit 1; }

# ---------------------------------------------------------------------------
# 3) Resources + manifest -> unaligned APK
# ---------------------------------------------------------------------------
RES_ZIP="$BUILD_DIR/res.zip"
rm -f "$RES_ZIP"
"$BUILD_TOOLS/aapt2" compile --dir packaging/android/res -o "$RES_ZIP"

VER="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
IFS=. read -r MA MI PA <<< "$VER"
# Keep versionCode monotonic with the earlier cargo-apk builds (base 16777730).
VERSION_CODE=$((16777730 + MA * 10000 + MI * 100 + PA))
MANIFEST="$BUILD_DIR/AndroidManifest.xml"
sed -e "s/__VERSION_NAME__/$VER/" -e "s/__VERSION_CODE__/$VERSION_CODE/" \
  packaging/android/AndroidManifest.xml > "$MANIFEST"

UNSIGNED="$BUILD_DIR/unsigned.apk"
rm -f "$UNSIGNED"
"$BUILD_TOOLS/aapt2" link -o "$UNSIGNED" -I "$ANDROID_JAR" --manifest "$MANIFEST" \
  -R "$RES_ZIP" --auto-add-overlay

# ---------------------------------------------------------------------------
# 4) Add native library + classes.dex (stored uncompressed), align, sign
# ---------------------------------------------------------------------------
STAGE="$BUILD_DIR/stage"
rm -rf "$STAGE"
mkdir -p "$STAGE/lib/$ABI_DIR"
cp "$SO" "$STAGE/lib/$ABI_DIR/librustycache.so"
cp "$DEX_DIR/classes.dex" "$STAGE/classes.dex"
UNSIGNED_ABS="$(cd "$(dirname "$UNSIGNED")" && pwd)/$(basename "$UNSIGNED")"
(cd "$STAGE" && zip -q "$UNSIGNED_ABS" "lib/$ABI_DIR/librustycache.so" classes.dex)

ALIGNED="$BUILD_DIR/aligned.apk"
rm -f "$ALIGNED"
"$BUILD_TOOLS/zipalign" -p -f 4 "$UNSIGNED" "$ALIGNED"

KEYSTORE="${ANDROID_KEYSTORE:-$HOME/.android/debug.keystore}"
KEYSTORE_PASS="${ANDROID_KEYSTORE_PASSWORD:-android}"
if [ ! -f "$KEYSTORE" ]; then
  mkdir -p "$(dirname "$KEYSTORE")"
  keytool -genkeypair -keystore "$KEYSTORE" -storepass "$KEYSTORE_PASS" \
    -alias androiddebugkey -keypass "$KEYSTORE_PASS" -keyalg RSA -keysize 2048 \
    -validity 10000 -dname "CN=Android Debug,O=Android,C=US" >/dev/null
fi

mkdir -p dist
OUT="dist/rustycache-${VER}-android-${ABI}.apk"
rm -f "$OUT"
"$BUILD_TOOLS/apksigner" sign --ks "$KEYSTORE" --ks-key-alias androiddebugkey \
  --ks-pass "pass:$KEYSTORE_PASS" --key-pass "pass:$KEYSTORE_PASS" \
  --v4-signing-enabled false \
  --out "$OUT" "$ALIGNED"
echo "APK: $OUT"
