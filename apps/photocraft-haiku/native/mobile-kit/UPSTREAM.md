# air/OS Mobile Kit

`MobileKit.h` is Mobile Kit version 4 from the air/OS Haiku fork, under the
MIT license (see the header). A pinned copy lets the host build with Haiku
SDKs that predate Mobile Kit; the kit is header-only.

[Upstream header at fd6760e](https://github.com/airos-works/haiku/blob/fd6760ec84510e306821b638fffeb90de5fc1ca6/headers/os/MobileKit.h):
the window skin is kept in a Haiku TLS slot (`tls_allocate`), not a
`thread_local`. runtime_loader has no static TLS block, and in a Rust PIE a
`thread_local` became a `TPOFF64` relocation (the app fails to load) or an
`%fs:-4` local-exec access (memory below the TLS slot array is overwritten).
Check a build with `readelf -rW BIN | grep TPOFF64` and
`objdump -d BIN | grep '%fs:'`.

Version 4 ([mobile-direct-touch branch](https://github.com/airos-works/haiku/blob/mobile-direct-touch/headers/os/MobileKit.h),
origin/master 0f7172b2e8 plus direct touch) adds `SetDirectTouch()`: the host's
`*_host_direct_touch` gives the shell the canvas rectangle where a finger draws instead of
panning. It keeps the TLS-slot `ThreadSkin()` above, `TableView::Invoke()` sending a row's
message once (`InvokeKind() == B_CONTROL_INVOKED`, 610010f56c), `PrepareWindow`'s filter for a
shell started later, and ActionSheet's anchoring to its owner's bottom edge. Check builds as
above: no `TPOFF64` relocation and no `%fs:` access.
