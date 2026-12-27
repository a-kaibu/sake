# sake の進み具合

ソースから `sake-progress` が数えた。手で直さない。版: 2026-12-27T07:03 (UTC) の d0fc758b。

| 全体 | 数 | 分母 | 割合 | |
|---|---:|---:|---:|---|
| Windows の関数 (32 ビット) | 2932 | 14484 | 20% | `████░░░░░░░░░░░░░░░░` |
| 同じく x64 から呼べる | 572 | 14484 | 3% | `░░░░░░░░░░░░░░░░░░░░` |
| COM の方法 | 3386 | 4103 | 82% | `████████████████░░░░` |

## Windows の関数

分母は、実機の Windows の DLL が公開する名前の全て (guest/exports*.golden)。文書の無い内部の名前も入るので、割合は低めに出る。

| DLL | 実装 | 公開 | 割合 | | x64 からも呼べる |
|---|---:|---:|---:|---|---:|
| ntdll | 5 | 2540 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 4 |
| kernel32 | 606 | 1664 | 36% | `███████░░░░░░░░░░░░░` | 224 |
| user32 | 417 | 1034 | 40% | `████████░░░░░░░░░░░░` | 185 |
| gdi32 | 264 | 993 | 26% | `█████░░░░░░░░░░░░░░░` | 55 |
| advapi32 | 142 | 851 | 16% | `███░░░░░░░░░░░░░░░░░` | 31 |
| gdiplus | 310 | 630 | 49% | `█████████░░░░░░░░░░░` | 0 |
| rpcrt4 | 11 | 570 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| ole32 | 37 | 479 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 9 |
| shell32 | 23 | 479 | 4% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| combase | 2 | 410 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| oleaut32 | 54 | 409 | 13% | `██░░░░░░░░░░░░░░░░░░` | 8 |
| shlwapi | 84 | 380 | 22% | `████░░░░░░░░░░░░░░░░` | 16 |
| opengl32 | 326 | 368 | 88% | `█████████████████░░░` | 0 |
| dnsapi | 7 | 351 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| d3dx9_35 | 123 | 334 | 36% | `███████░░░░░░░░░░░░░` | 0 |
| crypt32 | 14 | 310 | 4% | `░░░░░░░░░░░░░░░░░░░░` | 10 |
| kernel.appcore | 2 | 266 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| winmm | 62 | 192 | 32% | `██████░░░░░░░░░░░░░░` | 0 |
| ws2_32 | 30 | 181 | 16% | `███░░░░░░░░░░░░░░░░░` | 0 |
| imagehlp | 3 | 167 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| wintrust | 1 | 165 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| ncrypt | 22 | 162 | 13% | `██░░░░░░░░░░░░░░░░░░` | 0 |
| imm32 | 9 | 137 | 6% | `█░░░░░░░░░░░░░░░░░░░` | 2 |
| comctl32 | 31 | 118 | 26% | `█████░░░░░░░░░░░░░░░` | 11 |
| windowscodecs | 107 | 117 | 91% | `██████████████████░░` | 0 |
| shcore | 1 | 97 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| winhttp | 1 | 91 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| mpr | 1 | 85 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| uxtheme | 16 | 85 | 18% | `███░░░░░░░░░░░░░░░░░` | 3 |
| wtsapi32 | 10 | 76 | 13% | `██░░░░░░░░░░░░░░░░░░` | 0 |
| bcrypt | 15 | 60 | 25% | `█████░░░░░░░░░░░░░░░` | 7 |
| glu32 | 23 | 52 | 44% | `████████░░░░░░░░░░░░` | 0 |
| d3d11 | 2 | 51 | 3% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| hid | 1 | 47 | 2% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| msvfw32 | 3 | 47 | 6% | `█░░░░░░░░░░░░░░░░░░░` | 0 |
| dwmapi | 2 | 44 | 4% | `░░░░░░░░░░░░░░░░░░░░` | 2 |
| msacm32 | 21 | 44 | 47% | `█████████░░░░░░░░░░░` | 0 |
| usp10 | 22 | 44 | 50% | `██████████░░░░░░░░░░` | 0 |
| d3dcompiler_47 | 16 | 29 | 55% | `███████████░░░░░░░░░` | 0 |
| comdlg32 | 2 | 28 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 0 |
| psapi | 2 | 27 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 0 |
| cabinet | 4 | 26 | 15% | `███░░░░░░░░░░░░░░░░░` | 0 |
| ddraw | 8 | 22 | 36% | `███████░░░░░░░░░░░░░` | 0 |
| avrt | 2 | 20 | 10% | `██░░░░░░░░░░░░░░░░░░` | 0 |
| dxgi | 2 | 20 | 10% | `██░░░░░░░░░░░░░░░░░░` | 0 |
| d3d12 | 8 | 18 | 44% | `████████░░░░░░░░░░░░` | 0 |
| d3d9 | 10 | 17 | 58% | `███████████░░░░░░░░░` | 0 |
| version | 8 | 17 | 47% | `█████████░░░░░░░░░░░` | 1 |
| msdmo | 6 | 15 | 40% | `████████░░░░░░░░░░░░` | 0 |
| d2d1 | 11 | 13 | 84% | `████████████████░░░░` | 0 |
| dsound | 3 | 12 | 25% | `█████░░░░░░░░░░░░░░░` | 0 |
| bcryptprimitives | 1 | 11 | 9% | `█░░░░░░░░░░░░░░░░░░░` | 1 |
| xaudio2_8 | 5 | 11 | 45% | `█████████░░░░░░░░░░░` | 0 |
| xaudio2_9 | 5 | 10 | 50% | `██████████░░░░░░░░░░` | 0 |
| xinput1_3 | 7 | 8 | 87% | `█████████████████░░░` | 0 |
| xinput1_4 | 7 | 8 | 87% | `█████████████████░░░` | 0 |
| dinput | 2 | 7 | 28% | `█████░░░░░░░░░░░░░░░` | 0 |
| sfc | 1 | 7 | 14% | `██░░░░░░░░░░░░░░░░░░` | 0 |
| dinput8 | 1 | 6 | 16% | `███░░░░░░░░░░░░░░░░░` | 0 |
| d3d8 | 1 | 5 | 20% | `████░░░░░░░░░░░░░░░░` | 0 |
| msimg32 | 3 | 5 | 60% | `████████████░░░░░░░░` | 0 |
| xinput9_1_0 | 4 | 5 | 80% | `████████████████░░░░` | 0 |
| x3daudio1_7 | 2 | 2 | 100% | `████████████████████` | 0 |
| dwrite | 1 | 1 | 100% | `████████████████████` | 0 |

公開する名前をまだ測っていない DLL (実装の数だけ): d3d10 2、d3d10_1 2、msvcrt 327、userenv 1

## COM のインターフェイス

「中身が無い」は、表に場所はあるが呼ぶと止まる方法。分母は sake の表にあるインターフェイスだけで、表に載せていないインターフェイスは数えていない。

| DLL | インターフェイス | 中身あり | 中身が無い | 割合 | |
|---|---:|---:|---:|---:|---|
| d2d1 | 21 | 331 | 188 | 63% | `████████████░░░░░░░░` |
| d3d11 | 49 | 717 | 16 | 97% | `███████████████████░` |
| d3d12 | 12 | 43 | 108 | 28% | `█████░░░░░░░░░░░░░░░` |
| d3d8 | 10 | 225 | 0 | 100% | `████████████████████` |
| d3d9 | 16 | 288 | 15 | 95% | `███████████████████░` |
| d3dcompiler_47 | 5 | 45 | 0 | 100% | `████████████████████` |
| d3dx9_35 | 2 | 29 | 16 | 64% | `████████████░░░░░░░░` |
| ddraw | 29 | 575 | 27 | 95% | `███████████████████░` |
| dinput | 6 | 76 | 8 | 90% | `██████████████████░░` |
| dinput8 | 6 | 74 | 18 | 80% | `████████████████░░░░` |
| dsound | 8 | 105 | 3 | 97% | `███████████████████░` |
| dwrite | 22 | 257 | 135 | 65% | `█████████████░░░░░░░` |
| dxgi | 7 | 106 | 36 | 74% | `██████████████░░░░░░` |
| ole32 | 7 | 44 | 66 | 40% | `████████░░░░░░░░░░░░` |
| oleaut32 | 1 | 6 | 11 | 35% | `███████░░░░░░░░░░░░░` |
| quartz | 5 | 28 | 36 | 43% | `████████░░░░░░░░░░░░` |
| shlwapi | 1 | 14 | 0 | 100% | `████████████████████` |
| windowscodecs | 17 | 186 | 28 | 86% | `█████████████████░░░` |
| winmm | 8 | 49 | 6 | 89% | `█████████████████░░░` |
| xaudio2_7 | 5 | 86 | 0 | 100% | `████████████████████` |
| xaudio2_9 | 7 | 102 | 0 | 100% | `████████████████████` |

<details><summary>中身の無い方法があるインターフェイス</summary>

| インターフェイス | 中身あり | 中身が無い |
|---|---:|---|
| IMalloc (ole32) | 8 | QueryInterface |
| ITaskbarList4 (ole32) | 6 | AddTab, DeleteTab, ActivateTab, SetActiveAlt, MarkFullscreenWindow, RegisterTab, UnregisterTab, SetTabOrder, SetTabActive, ThumbBarAddButtons, ThumbBarUpdateButtons, ThumbBarSetImageList, SetOverlayIcon, SetThumbnailTooltip, SetThumbnailClip, SetTabProperties |
| IWbemServices (ole32) | 4 | OpenNamespace, CancelAsyncCall, QueryObjectSink, GetObject, GetObjectAsync, PutClass, PutClassAsync, DeleteClass, DeleteClassAsync, CreateClassEnum, CreateClassEnumAsync, PutInstance, PutInstanceAsync, DeleteInstance, DeleteInstanceAsync, CreateInstanceEnumAsync, ExecQuery, ExecQueryAsync, ExecNotificationQuery, ExecNotificationQueryAsync, ExecMethod, ExecMethodAsync |
| IEnumWbemClassObject (ole32) | 4 | Reset, NextAsync, Clone, Skip |
| IWbemClassObject (ole32) | 4 | GetQualifierSet, Put, Delete, GetNames, BeginEnumeration, Next, EndEnumeration, GetPropertyQualifierSet, Clone, GetObjectText, SpawnDerivedClass, SpawnInstance, CompareTo, GetPropertyOrigin, InheritsFrom, GetMethod, PutMethod, DeleteMethod, BeginMethodEnumeration, NextMethod, EndMethodEnumeration, GetMethodQualifierSet, GetMethodOrigin |
| IPicture (oleaut32) | 6 | QueryInterface, AddRef, get_hPal, set_hPal, get_CurDC, SelectPicture, get_KeepOriginalFormat, put_KeepOriginalFormat, PictureChanged, SaveAsFile, get_Attributes |
| IMMDeviceEnumerator (winmm) | 6 | RegisterEndpointNotificationCallback, UnregisterEndpointNotificationCallback |
| IPropertyStore (winmm) | 4 | GetCount, GetAt, SetValue, Commit |
| IDWriteTextRenderer (d2d1) | 9 | DrawInlineObject |
| ID2D1Factory2 (d2d1) | 25 | CreateWicBitmapRenderTarget, CreateDCRenderTarget, CreateDrawingStateBlock1, CreateGdiMetafile, RegisterEffectFromStream, RegisterEffectFromString, UnregisterEffect, GetRegisteredEffects, GetEffectProperties |
| ID2D1Multithread (d2d1) | 3 | GetMultithreadProtected, Enter, Leave |
| ID2D1RectangleGeometry (d2d1) | 5 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1RoundedRectangleGeometry (d2d1) | 5 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1EllipseGeometry (d2d1) | 5 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1GeometryGroup (d2d1) | 7 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1TransformedGeometry (d2d1) | 6 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1PathGeometry1 (d2d1) | 7 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen, Stream, ComputePointAndSegmentAtLength |
| ID2D1DrawingStateBlock1 (d2d1) | 8 | GetDescription1, SetDescription1 |
| ID2D1HwndRenderTarget (d2d1) | 51 | CreateSharedBitmap, CreateBitmapBrush, CreateRadialGradientBrush, CreateLayer, CreateMesh, FillMesh, FillOpacityMask, PushLayer, PopLayer |
| ID2D1BitmapRenderTarget (d2d1) | 49 | CreateSharedBitmap, CreateBitmapBrush, CreateRadialGradientBrush, CreateLayer, CreateMesh, FillMesh, FillOpacityMask, PushLayer, PopLayer |
| ID2D1Bitmap (d2d1) | 13 | GetColorContext, Map, Unmap |
| ID2D1DeviceContext (d2d1) | 60 | CreateSharedBitmap, CreateBitmapBrush, CreateRadialGradientBrush, CreateLayer, CreateMesh, FillMesh, FillOpacityMask, PushLayer, PopLayer, CreateBitmapFromWicBitmap, CreateColorContext, CreateColorContextFromFilename, CreateColorContextFromWicColorContext, CreateEffect, CreateGradientStopCollection, CreateImageBrush, CreateBitmapBrush, CreateCommandList, IsDxgiFormatSupported, IsBufferPrecisionSupported, GetImageLocalBounds, GetImageWorldBounds, GetGlyphRunWorldBounds, SetRenderingControls, DrawImage, DrawGdiMetafile, PushLayer, InvalidateEffectInputRectangle, GetEffectInvalidRectangleCount, GetEffectInvalidRectangles, GetEffectRequiredInputRectangles, FillOpacityMask, CreateFilledGeometryRealization, CreateStrokedGeometryRealization, DrawGeometryRealization, CreateInk, CreateInkStyle, CreateGradientMesh, CreateImageSourceFromWic, CreateLookupTable3D, CreateImageSourceFromDxgi, GetGradientMeshWorldBounds, DrawInk, DrawGradientMesh, DrawGdiMetafile1, CreateTransformedImageSource, CreateSpriteBatch, DrawSpriteBatch, CreateSvgGlyphStyle, DrawText1, DrawTextLayout1, DrawColorBitmapGlyphRun, DrawSvgGlyphRun, GetColorBitmapGlyphImage, GetSvgGlyphImage, CreateSvgDocument, DrawSvgDocument, CreateColorContextFromDxgiColorSpace, CreateColorContextFromSimpleColorProfile, BlendImage, GetPaintFeatureLevel, DrawPaintGlyphRun, DrawGlyphRunWithColorSupport |
| ID2D1GdiInteropRenderTarget (d2d1) | 3 | GetDC, ReleaseDC |
| ID2D1Device (d2d1) | 15 | CreatePrintControl, GetRenderingPriority, SetRenderingPriority, FlushDeviceContexts, GetDxgiDevice, SetMaximumColorGlyphCacheMemory, GetMaximumColorGlyphCacheMemory |
| ID3D11Device3 (d3d11) | 60 | CreateGeometryShaderWithStreamOutput, OpenSharedResource, OpenSharedResource1, OpenSharedResourceByName, GetResourceTiling |
| ID3D10Device1 (d3d11) | 98 | DrawAuto, CreateGeometryShaderWithStreamOutput, OpenSharedResource |
| ID3D11DeviceContext2 (d3d11) | 136 | DrawAuto, CopyStructureCount, UpdateTileMappings, CopyTileMappings, CopyTiles, UpdateTiles, ResizeTilePool, TiledResourceBarrier |
| ID3D12Debug6 (d3d12) | 3 | EnableDebugLayer, SetEnableGPUBasedValidation, SetEnableSynchronizedCommandQueueValidation, SetGPUBasedValidationFlags, DisableDebugLayer, SetEnableAutoName, SetForceLegacyBarrierValidation |
| ID3D12Debug1 (d3d12) | 3 | EnableDebugLayer, SetEnableGPUBasedValidation, SetEnableSynchronizedCommandQueueValidation |
| ID3D12Debug2 (d3d12) | 3 | SetGPUBasedValidationFlags |
| ID3D12Tools (d3d12) | 3 | EnableShaderInstrumentation, ShaderInstrumentationEnabled |
| ID3D12DeviceRemovedExtendedDataSettings2 (d3d12) | 3 | SetAutoBreadcrumbsEnablement, SetPageFaultEnablement, SetWatsonDumpEnablement, SetBreadcrumbContextEnablement, UseMarkersOnlyAutoBreadcrumbs |
| ID3D12SDKConfiguration1 (d3d12) | 3 | SetSDKVersion, CreateDeviceFactory, FreeUnusedSDKs |
| ID3D12DeviceFactory (d3d12) | 3 | InitializeFromGlobalState, ApplyToGlobalState, SetFlags, GetFlags, GetConfigurationInterface, EnableExperimentalFeatures, CreateDevice |
| ID3D12DeviceConfiguration (d3d12) | 3 | GetDesc, GetEnabledExperimentalFeatures, SerializeVersionedRootSignature, CreateVersionedRootSignatureDeserializer |
| ID3D12Device (d3d12) | 7 | GetPrivateData, SetPrivateData, SetPrivateDataInterface, SetName, CreateCommandQueue, CreateCommandAllocator, CreateGraphicsPipelineState, CreateComputePipelineState, CreateCommandList, CheckFeatureSupport, CreateDescriptorHeap, CreateRootSignature, CreateConstantBufferView, CreateShaderResourceView, CreateUnorderedAccessView, CreateRenderTargetView, CreateDepthStencilView, CreateSampler, CopyDescriptors, CopyDescriptorsSimple, GetResourceAllocationInfo, GetCustomHeapProperties, CreateCommittedResource, CreateHeap, CreatePlacedResource, CreateReservedResource, CreateSharedHandle, OpenSharedHandle, OpenSharedHandleByName, MakeResident, Evict, CreateFence, GetCopyableFootprints, CreateQueryHeap, SetStablePowerState, CreateCommandSignature, GetResourceTiling, CreatePipelineLibrary, SetEventOnMultipleFenceCompletion, SetResidencyPriority, CreatePipelineState, OpenExistingHeapFromAddress, OpenExistingHeapFromFileMapping, EnqueueMakeResident, CreateCommandList1, CreateProtectedResourceSession, CreateCommittedResource1, CreateHeap1, CreateReservedResource1, GetResourceAllocationInfo1, CreateLifetimeTracker, RemoveDevice, EnumerateMetaCommands, EnumerateMetaCommandParameters, CreateMetaCommand, CreateStateObject, GetRaytracingAccelerationStructurePrebuildInfo, CheckDriverMatchingIdentifier, SetBackgroundProcessingMode, AddToStateObject, CreateProtectedResourceSession1, GetResourceAllocationInfo2, CreateCommittedResource2, CreatePlacedResource1, CreateSamplerFeedbackUnorderedAccessView, GetCopyableFootprints1, CreateShaderCacheSession, ShaderCacheControl, CreateCommandQueue1, CreateCommittedResource3, CreatePlacedResource2, CreateReservedResource2, CreateSampler2, GetResourceAllocationInfo3, OpenExistingHeapFromAddress1, CreateRootSignatureFromSubobjectInLibrary |
| IDirect3D9 (d3d9) | 16 | RegisterSoftwareDevice |
| IDirect3DDevice9 (d3d9) | 110 | EvictManagedResources, SetCursorProperties, SetCursorPosition, GetFrontBufferData, ValidateDevice, ProcessVertices, DrawRectPatch, DrawTriPatch, DeletePatch |
| IDirect3DVertexShader9 (d3d9) | 4 | QueryInterface |
| IDirect3DPixelShader9 (d3d9) | 4 | QueryInterface |
| IDirect3DSwapChain9 (d3d9) | 9 | GetFrontBufferData |
| IDirect3DStateBlock9 (d3d9) | 5 | QueryInterface |
| IDirect3DShaderValidator9 (d3d9) | 5 | QueryInterface |
| ID3DXConstantTable (d3dx9_35) | 11 | SetDefaults, SetValue, SetBool, SetBoolArray, SetInt, SetIntArray, SetFloat, SetFloatArray, SetVector, SetVectorArray, SetMatrix, SetMatrixArray, SetMatrixPointerArray, SetMatrixTranspose, SetMatrixTransposeArray, SetMatrixTransposePointerArray |
| IDirect3D (ddraw) | 6 | Initialize, CreateLight, CreateMaterial |
| IDirect3D3 (ddraw) | 10 | EnumZBufferFormats, EvictManagedTextures |
| IDirect3DDevice (ddraw) | 16 | GetCaps, SwapTextureHandles, GetStats, Pick, GetPickRecords, EnumTextureFormats |
| IDirect3DDevice2 (ddraw) | 32 | SwapTextureHandles |
| IDirect3DTexture (ddraw) | 3 | Initialize, GetHandle, PaletteChanged, Load, Unload |
| IDirect3DTexture2 (ddraw) | 5 | PaletteChanged |
| IDirect3DViewport3 (ddraw) | 20 | Initialize |
| IDirect3DMaterial (ddraw) | 6 | Initialize, Reserve, Unreserve |
| IDirect3DLight (ddraw) | 5 | Initialize |
| IDirect3DExecuteBuffer (ddraw) | 6 | QueryInterface, Initialize, Validate, Optimize |
| IDirectInputA (dinput) | 9 | RunControlPanel |
| IDirectInputW (dinput) | 9 | RunControlPanel |
| IDirectInputDeviceA (dinput) | 26 | RunControlPanel, EnumEffectsInFile, WriteEffectToFile |
| IDirectInputDeviceW (dinput) | 26 | RunControlPanel, EnumEffectsInFile, WriteEffectToFile |
| IDirectInput8A (dinput8) | 8 | RunControlPanel, EnumDevicesBySemantics, ConfigureDevices |
| IDirectInput8W (dinput8) | 8 | RunControlPanel, EnumDevicesBySemantics, ConfigureDevices |
| IDirectInputDevice8A (dinput8) | 26 | RunControlPanel, EnumEffectsInFile, WriteEffectToFile, BuildActionMap, SetActionMap, GetImageInfo |
| IDirectInputDevice8W (dinput8) | 26 | RunControlPanel, EnumEffectsInFile, WriteEffectToFile, BuildActionMap, SetActionMap, GetImageInfo |
| IDirectSoundBuffer8 (dsound) | 21 | SetFX, AcquireResources, GetObjectInPath |
| IDWriteFactory7 (dwrite) | 20 | CreateCustomFontCollection, RegisterFontCollectionLoader, UnregisterFontCollectionLoader, CreateFontFileReference, CreateCustomFontFileReference, CreateFontFace, RegisterFontFileLoader, UnregisterFontFileLoader, CreateTypography, GetGdiInterop, CreateEllipsisTrimmingSign, CreateTextAnalyzer, CreateGlyphRunAnalysis, GetEudcFontCollection, CreateFontFallbackBuilder, CreateGlyphRunAnalysis, CreateGlyphRunAnalysis, CreateFontFaceReferenceFromFile, CreateFontFaceReference, GetSystemFontSet, CreateFontSetBuilder, CreateFontCollectionFromFontSet, GetFontDownloadQueue, ComputeGlyphOriginsWithoutTransform, ComputeGlyphOrigins, CreateFontSetBuilder, CreateInMemoryFontFileLoader, CreateHttpFontFileLoader, AnalyzeContainerType, UnpackFontFile, CreateFontFaceReference, CreateFontResource, GetSystemFontSet, CreateFontCollectionFromFontSet, CreateFontSetBuilder, CreateTextFormat, GetSystemFontSet |
| IDWriteTextFormat3 (dwrite) | 41 | SetFontAxisValues, GetFontAxisValues |
| IDWriteTextLayout4 (dwrite) | 79 | GetOverhangMetrics, DetermineMinWidth, HitTestPoint, HitTestTextPosition, HitTestTextRange, SetPairKerning, GetPairKerning, InvalidateLayout, SetFontAxisValues, GetFontAxisValues |
| IDWriteFontCollection3 (dwrite) | 8 | GetFontSet, GetFontFamily, GetFontFamily, GetMatchingFonts, GetFontSet, GetExpirationEvent |
| IDWriteFontFamily2 (dwrite) | 9 | GetFontLocality, GetFont, GetFontFaceReference, GetMatchingFonts, GetFontSet |
| IDWriteFontList2 (dwrite) | 6 | GetFontLocality, GetFont, GetFontFaceReference, GetFontSet |
| IDWriteFont3 (dwrite) | 14 | GetMetrics, GetPanose, GetUnicodeRanges, IsMonospacedFont, IsColorFont, CreateFontFace, Equals, GetFontFaceReference, HasCharacter, GetLocality |
| IDWriteFontFace7 (dwrite) | 17 | GetGdiCompatibleGlyphMetrics, GetMetrics, GetGdiCompatibleMetrics, GetCaretMetrics, GetUnicodeRanges, IsMonospacedFont, GetDesignGlyphAdvances, GetGdiCompatibleGlyphAdvances, GetKerningPairAdjustments, HasKerningPairs, GetRecommendedRenderingMode, GetVerticalGlyphVariants, HasVerticalGlyphVariants, IsColorFont, GetColorPaletteCount, GetPaletteEntryCount, GetPaletteEntries, GetRecommendedRenderingMode, GetFontFaceReference, GetPanose, GetWeight, GetStretch, GetStyle, GetFamilyNames, GetFaceNames, GetInformationalStrings, HasCharacter, GetRecommendedRenderingMode, IsCharacterLocal, IsGlyphLocal, AreCharactersLocal, AreGlyphsLocal, GetGlyphImageFormats, GetGlyphImageFormats2, GetGlyphImageData, ReleaseGlyphImageData, GetFontAxisValueCount, GetFontAxisValues, HasVariations, GetFontResource, Equals, GetFamilyNames, GetFaceNames, GetPaintFeatureLevel, CreatePaintReader |
| IDWriteFontFaceReference (dwrite) | 3 | CreateFontFace, CreateFontFaceWithSimulations, Equals, GetFontFaceIndex, GetSimulations, GetFontFile, GetLocalFileSize, GetFileSize, GetFileTime, GetLocality, EnqueueFontDownloadRequest, EnqueueCharacterDownloadRequest, EnqueueGlyphDownloadRequest, EnqueueFileFragmentDownloadRequest |
| IDWriteLocalFontFileLoader (dwrite) | 6 | CreateStreamFromKey |
| IDWriteFontFallback1 (dwrite) | 4 | MapCharacters |
| IDXGIFactory2 (dxgi) | 23 | CreateSwapChainForCoreWindow, CreateSwapChainForComposition |
| IDXGIOutput (dxgi) | 9 | FindClosestMatchingMode, WaitForVBlank, TakeOwnership, ReleaseOwnership, GetGammaControlCapabilities, SetGammaControl, GetGammaControl, SetDisplaySurface, GetDisplaySurfaceData, GetFrameStatistics |
| IDXGISwapChain3 (dxgi) | 21 | GetCoreWindow, Present1, IsTemporaryMonoSupported, GetRestrictToOutput, SetBackgroundColor, GetBackgroundColor, SetRotation, GetRotation, SetSourceSize, GetSourceSize, SetMaximumFrameLatency, GetMaximumFrameLatency, GetFrameLatencyWaitableObject, SetMatrixTransform, GetMatrixTransform, GetCurrentBackBufferIndex, CheckColorSpaceSupport, SetColorSpace1, ResizeBuffers1 |
| IDXGIResource1 (dxgi) | 11 | GetSharedHandle, CreateSubresourceSurface, CreateSharedHandle |
| IDXGISurface2 (dxgi) | 12 | GetDC, ReleaseDC |
| IGraphBuilder (quartz) | 4 | AddFilter, RemoveFilter, EnumFilters, FindFilterByName, ConnectDirect, Reconnect, Disconnect, SetDefaultSyncSource, Connect, Render, AddSourceFilter, SetLogFile, Abort, ShouldOperationContinue |
| IMediaControl (quartz) | 7 | GetTypeInfoCount, GetTypeInfo, GetIDsOfNames, Invoke, RenderFile, AddSourceFilter, get_FilterCollection, get_RegFilterCollection, StopWhenReady |
| IMediaEvent (quartz) | 7 | GetTypeInfoCount, GetTypeInfo, GetIDsOfNames, Invoke, GetEventHandle, CancelDefaultHandling, RestoreDefaultHandling, FreeEventParams, GetNotifyFlags |
| IBasicAudio (quartz) | 7 | GetTypeInfoCount, GetTypeInfo, GetIDsOfNames, Invoke |
| IWICBitmapDecoder (windowscodecs) | 11 | QueryCapability, Initialize, GetDecoderInfo |
| IWICImagingFactory (windowscodecs) | 16 | CreateDecoderFromFileHandle, CreateDecoder, CreateEncoder, CreateColorContext, CreateColorTransformer, CreateBitmapFromHBITMAP, CreateBitmapFromHICON, CreateComponentEnumerator, CreateFastMetadataEncoderFromDecoder, CreateFastMetadataEncoderFromFrameDecode, CreateQueryWriter, CreateQueryWriterFromReader |
| IWICImagingFactory2 (windowscodecs) | 16 | CreateDecoderFromFileHandle, CreateDecoder, CreateEncoder, CreateColorContext, CreateColorTransformer, CreateBitmapFromHBITMAP, CreateBitmapFromHICON, CreateComponentEnumerator, CreateFastMetadataEncoderFromDecoder, CreateFastMetadataEncoderFromFrameDecode, CreateQueryWriter, CreateQueryWriterFromReader, CreateImageEncoder |

</details>

## Linux

システムコールの分母は Linux の i386 の表の番号の数。

| 項目 | 数 | 分母 | 割合 |
|---|---:|---:|---:|
| i386 のシステムコール | 225 | 451 | 49% |
| Arm64 のシステムコール | 161 | - | - |
| 実機と比べている C のプログラム | 18 | - | - |

## Mac

libSystem と AppKit などは本物の名前の一覧をまだ持たないので、数だけ。

| 項目 | 数 | 分母 | 割合 |
|---|---:|---:|---:|
| libSystem の名前 | 139 | - | - |
| libobjc の名前 | 19 | - | - |
| Foundation・CoreFoundation の名前 | 3 | - | - |
| AppKit の名前 | 33 | - | - |
| 実機と比べている Objective-C のプログラム | 23 | - | - |

## 体験版

届いた段の記録 (docs/trial-stages.tsv)。合否を見るのはタイトル画面まで。

| 項目 | 数 | 分母 | 割合 |
|---|---:|---:|---:|
| タイトル画面まで届いた | 8 | 8 | 100% |
| 画面で合否を見ている | 8 | 19 | 42% |

## 負債

2026-12-26T10:59 (UTC) と今の比べ。上の五つは architecture.toml の上限の合計で、増える変更は検査で落ちる。

| 負債 | 始め | 今 |
|---|---:|---:|
| 状態に触る側に残る計算 | 4172 | 586 |
| 失敗を隠しうる所 | 261 | 35 |
| 試験も証明も無い pub fn | 1138 | 0 |
| 取り違えやすい引数の pub fn | 398 | 85 |
| Flux の検査を外した所 | 0 | 16 |
| 32/64 ビットの手書きの表の行 | 521 | 35 |
| 300 行を超えるファイル | 929 | 926 |
| 扱わない使い方の種類 | 2337 | 2508 |
| 断る所 | 4112 | 4565 |
| 純粋な側の割合 (%) | 48 | 55 |

製品のコードは 478310 行 (空行・コメント・試験・証明・開発の道具を除く)。

```mermaid
pie showData
  title 製品のコードの置き場 (行)
  "純粋 (状態を引数で受ける)" : 265116
  "ゲストの状態に触る" : 208706
  "ホストに触る" : 4488
```

```mermaid
xychart-beta
  title "純粋な側の割合 (%)"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07"]
  y-axis "数"
  line [48, 50, 50, 50, 51, 52, 53, 55, 55]
```

```mermaid
xychart-beta
  title "状態に触る側に残る計算"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07"]
  y-axis "数"
  line [4172, 3372, 3212, 3202, 2645, 1961, 1381, 636, 586]
```

```mermaid
xychart-beta
  title "失敗を隠しうる所"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07"]
  y-axis "数"
  line [261, 261, 261, 261, 237, 64, 43, 35, 35]
```

```mermaid
xychart-beta
  title "300 行を超えるファイル"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07"]
  y-axis "数"
  line [929, 956, 958, 958, 994, 915, 916, 935, 926]
```

<details><summary>crate ごとの扱わない使い方</summary>

| crate | 理由の種類 | 断る所 |
|---|---:|---:|
| sake-user32 | 648 | 1075 |
| sake-kernel32 | 79 | 546 |
| sake-gdi32 | 209 | 508 |
| sake-d3d9 | 95 | 279 |
| sake-services | 140 | 268 |
| sake-dxgi | 118 | 244 |
| sake-advapi32 | 101 | 212 |
| sake-winmm | 110 | 187 |
| sake-ddraw | 72 | 166 |
| sake-gdiplus | 69 | 119 |
| sake-d3d12 | 64 | 114 |
| sake-windowscodecs | 28 | 113 |
| sake-display | 46 | 93 |
| sake-ole32 | 0 | 82 |
| sake | 5 | 80 |
| sake-comctl32 | 27 | 71 |
| sake-dwrite | 23 | 68 |
| sake-shlwapi | 23 | 59 |
| sake-oleaut32 | 62 | 53 |
| sake-dsound | 25 | 48 |
| sake-media | 41 | 47 |
| sake-input | 21 | 46 |
| sake-msacm32 | 16 | 41 |
| sake-quartz | 18 | 19 |
| sake-opengl32 | 16 | 18 |
| sake-wow | 0 | 9 |
| sake-kernel32-core | 390 | 0 |
| sake-ole32-core | 53 | 0 |
| sake-win16-core | 9 | 0 |

</details>
