/* Hand-written for Silberling (replaces meson's configure_file, see PINNED.md).
 * Built by rust/silberling-core/build.rs with the `cc` crate for Android (arm64-v8a, x86_64)
 * and the Linux host (tests). No external decoder library is loaded; the builtin
 * file/stream input is always used (see PINNED.md, local patch). */
#define PACKAGE_VERSION "8.0.0"
#define UNUSED __attribute__((unused))
#define HAVE_DLFCN_H 1
#define HAVE_STRERROR_R 1
