# Android crash: root causes, fixes and device evidence

## 1. Crash 1 — prepass view layout (fixed in build 38)

Build-37 diagnostics ran on the arm64 phone (Mali-G57 MC2, GLES 3.2, driver
`v1.r54p1`). The first frame failed while creating a bind group layout:

```
In Device::create_bind_group_layout, label = 'prepass_view_layout_no_motion_vectors'
  Binding 14 entry is invalid
  Downlevel flags DownlevelFlags(VERTEX_STORAGE) are required but not supported on the device.
```

**Root cause.** `RenderDevice::get_supported_read_only_binding_type` decides between
storage and uniform buffers by comparing `limits.max_storage_buffers_per_shader_stage`
only. The Mali driver reports 35, so Bevy chose storage buffers and declared binding 14
(`visibility_ranges`) with `VERTEX_FRAGMENT` visibility. wgpu validates a different
thing — `DownlevelFlags::VERTEX_STORAGE` — which the adapter does not have. The limit and
the enforced capability disagreed, and Bevy trusted the limit.

**Fix.** `vendor/bevy_render/src/renderer/mod.rs`: when the priority is `Functionality`
and the adapter lacks `DownlevelFlags::VERTEX_STORAGE`, request
`max_storage_buffers_per_shader_stage = 0`. Bevy's existing, tested degradation then
applies to every layout: uniform buffers, `AVAILABLE_STORAGE_BUFFER_BINDINGS == 0`, and
the visibility-range uniform buffer. No per-layout special case, no hidden error.

Also fixed in build 38: the exit log read `RenderedFrames` from the world after
`App::run()` had replaced the app with `App::empty()`, which panicked. It is now an
`Arc<AtomicU64>` shared with the caller.

**Evidence it worked (build 38 on the phone).** The log shows
`Vertex stage storage buffers are unsupported by this adapter; falling back to uniform
buffers for all storage-buffer bindings.`, `max_storage_buffers_per_shader_stage: 0`, no
prepass layout error, and `app.run() returned Error(1) after 345 frames`. The startup
crash is gone.

## 2. Crash 2 — SSAO compute pipeline (fixed in build 39)

After 345 frames the app exited with:

```
In Device::create_compute_pipeline, label = 'ssao_preprocess_depth_pipeline'
  Internal error: 0:81: S0001: No matching overload for function 'textureGatherOffset' found
```

**Root cause.** The SSAO passes gather texture samples with an offset
(`textureGather(..., vec2<i32>(1i, 1i))` in `preprocess_depth.wesl`, and offsets in
`ssao.wesl` and `spatial_denoise.wesl`). naga translates that to `textureGatherOffset`.
Mali's GLSL ES compiler exposes no overload of that function, so pipeline creation fails
and `bevy_render::error_handler` quits the app.

The pipeline is queued eagerly by `SsaoPipelines::from_world` at render startup, whether
or not any camera uses SSAO — and this game never adds the
`ScreenSpaceAmbientOcclusion` component (`rg` finds no use in `crates/`). So a feature the
game does not draw was taking the app down.

**Fix.** `vendor/bevy_pbr/src/ssao/mod.rs`: extend the existing capability gate in
`ScreenSpaceAmbientOcclusionPlugin::finish`. It already refuses to load when
`max_storage_textures_per_shader_stage < 5`; on Android it now also refuses to load,
logging:

```
ScreenSpaceAmbientOcclusionPlugin not loaded. The GLES shader compiler has no
`textureGatherOffset` overload, which the SSAO passes require.
```

Returning before `init_gpu_resource` and the `add_systems` chain means neither the
pipelines nor the render-graph node are installed, so nothing can ask for a missing
resource. This mirrors the OIT, GPU-clustering and GPU-preprocessing degradations the
renderer already performs, and SSAO remains active on backends that can compile it.

Android is GLES-only in this build (`supported_wgpu_backends`), so the platform check is
the honest test available: wgpu reports no downlevel capability for texture gather.

## 3. Files changed (cumulative)

| File | Change |
| --- | --- |
| `vendor/bevy_render/src/renderer/mod.rs` | Vertex-storage fallback: zero storage buffers when `DownlevelFlags::VERTEX_STORAGE` is missing. |
| `vendor/bevy_pbr/src/ssao/mod.rs` | Skip the SSAO plugin on Android and log the `textureGatherOffset` reason. |
| `crates/game/src/android_diagnostics.rs` | `RenderedFrames` is a shared `Arc<AtomicU64>`; crash-log layer; full `RenderError` dump before exit. |
| `crates/game/src/lib.rs` | Passes the frame-count handle; logs `app.run()` result. |

## 4. Not verified here

- Build 39 on the phone. No phone is attached to this machine, so the next log has to
  confirm it.
- Any pipeline that has not yet been reached. Build 38 reached frame 345, so the paths up
  to and including SSAO pipeline creation are exercised; later background systems (decals,
  volumetric fog, light probes, world rendering) have not been proven on this driver.
- In-world rendering: no retail `.z2f` archives exist locally.

## 5. What the next log should show

- No `ssao_preprocess_depth_pipeline` error, and the
  `ScreenSpaceAmbientOcclusionPlugin not loaded` warning instead.
- `app.run() returned ... after N frames` with a much larger N, or a new error naming the
  next unsupported feature.
- If a new error names a shader intrinsic, the same method applies: identify the pipeline,
  read its shader, and either degrade that pass or gate the feature with a warning — never
  silence the error handler.
