# sake の進み具合

ソースから `sake-progress` が数えた。手で直さない。版: 2026-12-31T01:10 (UTC) の cb4585da。

| 全体 | 数 | 分母 | 割合 | |
|---|---:|---:|---:|---|
| Windows の関数 (32 ビット) | 3084 | 14783 | 20% | `████░░░░░░░░░░░░░░░░` |
| 同じく x64 から呼べる | 1389 | 14783 | 9% | `█░░░░░░░░░░░░░░░░░░░` |
| COM の方法 | 3649 | 4358 | 83% | `████████████████░░░░` |

## Windows の関数

分母は、実機の Windows の DLL が公開する名前の全て (guest/exports*.golden)。文書の無い内部の名前も入るので、割合は低めに出る。

| DLL | 実装 | 公開 | 割合 | | x64 からも呼べる |
|---|---:|---:|---:|---|---:|
| ntdll | 5 | 2540 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 5 |
| kernel32 | 608 | 1664 | 36% | `███████░░░░░░░░░░░░░` | 258 |
| user32 | 470 | 1034 | 45% | `█████████░░░░░░░░░░░` | 341 |
| gdi32 | 264 | 993 | 26% | `█████░░░░░░░░░░░░░░░` | 125 |
| advapi32 | 174 | 851 | 20% | `████░░░░░░░░░░░░░░░░` | 174 |
| gdiplus | 316 | 630 | 50% | `██████████░░░░░░░░░░` | 0 |
| rpcrt4 | 11 | 570 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 11 |
| ole32 | 37 | 479 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 18 |
| shell32 | 34 | 479 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 31 |
| combase | 2 | 410 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 2 |
| oleaut32 | 54 | 409 | 13% | `██░░░░░░░░░░░░░░░░░░` | 8 |
| shlwapi | 84 | 380 | 22% | `████░░░░░░░░░░░░░░░░` | 83 |
| opengl32 | 326 | 368 | 88% | `█████████████████░░░` | 0 |
| dnsapi | 14 | 351 | 3% | `░░░░░░░░░░░░░░░░░░░░` | 14 |
| d3dx9_35 | 129 | 334 | 38% | `███████░░░░░░░░░░░░░` | 0 |
| crypt32 | 14 | 310 | 4% | `░░░░░░░░░░░░░░░░░░░░` | 14 |
| wininet | 20 | 299 | 6% | `█░░░░░░░░░░░░░░░░░░░` | 20 |
| kernel.appcore | 2 | 266 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 2 |
| winmm | 64 | 192 | 33% | `██████░░░░░░░░░░░░░░` | 64 |
| ws2_32 | 30 | 181 | 16% | `███░░░░░░░░░░░░░░░░░` | 30 |
| imagehlp | 9 | 167 | 5% | `█░░░░░░░░░░░░░░░░░░░` | 9 |
| wintrust | 1 | 165 | 0% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| ncrypt | 22 | 162 | 13% | `██░░░░░░░░░░░░░░░░░░` | 22 |
| imm32 | 9 | 137 | 6% | `█░░░░░░░░░░░░░░░░░░░` | 9 |
| comctl32 | 36 | 118 | 30% | `██████░░░░░░░░░░░░░░` | 25 |
| windowscodecs | 107 | 117 | 91% | `██████████████████░░` | 0 |
| shcore | 1 | 97 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| winhttp | 1 | 91 | 1% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| mpr | 2 | 85 | 2% | `░░░░░░░░░░░░░░░░░░░░` | 2 |
| uxtheme | 17 | 85 | 20% | `████░░░░░░░░░░░░░░░░` | 17 |
| wtsapi32 | 10 | 76 | 13% | `██░░░░░░░░░░░░░░░░░░` | 10 |
| bcrypt | 15 | 60 | 25% | `█████░░░░░░░░░░░░░░░` | 15 |
| glu32 | 23 | 52 | 44% | `████████░░░░░░░░░░░░` | 0 |
| d3d11 | 2 | 51 | 3% | `░░░░░░░░░░░░░░░░░░░░` | 0 |
| hid | 1 | 47 | 2% | `░░░░░░░░░░░░░░░░░░░░` | 1 |
| msvfw32 | 3 | 47 | 6% | `█░░░░░░░░░░░░░░░░░░░` | 3 |
| dwmapi | 2 | 44 | 4% | `░░░░░░░░░░░░░░░░░░░░` | 2 |
| msacm32 | 21 | 44 | 47% | `█████████░░░░░░░░░░░` | 0 |
| usp10 | 22 | 44 | 50% | `██████████░░░░░░░░░░` | 22 |
| d3dcompiler_47 | 16 | 29 | 55% | `███████████░░░░░░░░░` | 0 |
| comdlg32 | 2 | 28 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 2 |
| psapi | 2 | 27 | 7% | `█░░░░░░░░░░░░░░░░░░░` | 2 |
| cabinet | 4 | 26 | 15% | `███░░░░░░░░░░░░░░░░░` | 4 |
| ddraw | 8 | 22 | 36% | `███████░░░░░░░░░░░░░` | 0 |
| avrt | 2 | 20 | 10% | `██░░░░░░░░░░░░░░░░░░` | 2 |
| dxgi | 2 | 20 | 10% | `██░░░░░░░░░░░░░░░░░░` | 0 |
| d3d12 | 8 | 18 | 44% | `████████░░░░░░░░░░░░` | 0 |
| d3d9 | 10 | 17 | 58% | `███████████░░░░░░░░░` | 0 |
| version | 8 | 17 | 47% | `█████████░░░░░░░░░░░` | 8 |
| msdmo | 6 | 15 | 40% | `████████░░░░░░░░░░░░` | 6 |
| d2d1 | 11 | 13 | 84% | `████████████████░░░░` | 1 |
| dsound | 3 | 12 | 25% | `█████░░░░░░░░░░░░░░░` | 0 |
| bcryptprimitives | 1 | 11 | 9% | `█░░░░░░░░░░░░░░░░░░░` | 1 |
| xaudio2_8 | 5 | 11 | 45% | `█████████░░░░░░░░░░░` | 0 |
| xaudio2_9 | 5 | 10 | 50% | `██████████░░░░░░░░░░` | 0 |
| xinput1_3 | 7 | 8 | 87% | `█████████████████░░░` | 7 |
| xinput1_4 | 7 | 8 | 87% | `█████████████████░░░` | 7 |
| dinput | 2 | 7 | 28% | `█████░░░░░░░░░░░░░░░` | 0 |
| sfc | 1 | 7 | 14% | `██░░░░░░░░░░░░░░░░░░` | 1 |
| dinput8 | 1 | 6 | 16% | `███░░░░░░░░░░░░░░░░░` | 0 |
| d3d8 | 1 | 5 | 20% | `████░░░░░░░░░░░░░░░░` | 0 |
| msimg32 | 3 | 5 | 60% | `████████████░░░░░░░░` | 3 |
| xinput9_1_0 | 4 | 5 | 80% | `████████████████░░░░` | 4 |
| x3daudio1_7 | 2 | 2 | 100% | `████████████████████` | 0 |
| dwrite | 1 | 1 | 100% | `████████████████████` | 1 |

公開する名前をまだ測っていない DLL (実装の数だけ): d3d10 2、d3d10_1 2、msvcrt 327、userenv 1

## COM のインターフェイス

「中身が無い」は、表に場所はあるが呼ぶと止まる方法。分母は sake の表にあるインターフェイスだけで、表に載せていないインターフェイスは数えていない。

| DLL | インターフェイス | 中身あり | 中身が無い | 割合 | |
|---|---:|---:|---:|---:|---|
| d2d1 | 26 | 477 | 163 | 74% | `██████████████░░░░░░` |
| d3d11 | 48 | 710 | 14 | 98% | `███████████████████░` |
| d3d12 | 12 | 43 | 108 | 28% | `█████░░░░░░░░░░░░░░░` |
| d3d8 | 10 | 225 | 0 | 100% | `████████████████████` |
| d3d9 | 16 | 288 | 15 | 95% | `███████████████████░` |
| d3dcompiler_47 | 5 | 45 | 0 | 100% | `████████████████████` |
| d3dx9_35 | 5 | 93 | 63 | 59% | `███████████░░░░░░░░░` |
| ddraw | 29 | 602 | 0 | 100% | `████████████████████` |
| dinput | 6 | 76 | 8 | 90% | `██████████████████░░` |
| dinput8 | 6 | 74 | 18 | 80% | `████████████████░░░░` |
| dsound | 8 | 105 | 3 | 97% | `███████████████████░` |
| dwrite | 22 | 257 | 135 | 65% | `█████████████░░░░░░░` |
| dxgi | 8 | 117 | 35 | 76% | `███████████████░░░░░` |
| ole32 | 7 | 44 | 66 | 40% | `████████░░░░░░░░░░░░` |
| oleaut32 | 1 | 6 | 11 | 35% | `███████░░░░░░░░░░░░░` |
| quartz | 5 | 28 | 36 | 43% | `████████░░░░░░░░░░░░` |
| shell32 | 4 | 22 | 0 | 100% | `████████████████████` |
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
| ID2D1Factory2 (d2d1) | 27 | CreateDrawingStateBlock1, CreateGdiMetafile, RegisterEffectFromStream, RegisterEffectFromString, UnregisterEffect, GetRegisteredEffects, GetEffectProperties |
| ID2D1Multithread (d2d1) | 3 | GetMultithreadProtected, Enter, Leave |
| ID2D1RectangleGeometry (d2d1) | 5 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1RoundedRectangleGeometry (d2d1) | 5 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1EllipseGeometry (d2d1) | 5 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1GeometryGroup (d2d1) | 7 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1TransformedGeometry (d2d1) | 6 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen |
| ID2D1PathGeometry1 (d2d1) | 7 | GetBounds, GetWidenedBounds, StrokeContainsPoint, FillContainsPoint, CompareWithGeometry, Simplify, Tessellate, CombineWithGeometry, Outline, ComputeArea, ComputeLength, ComputePointAtLength, Widen, Stream, ComputePointAndSegmentAtLength |
| ID2D1DrawingStateBlock1 (d2d1) | 8 | GetDescription1, SetDescription1 |
| ID2D1DCRenderTarget (d2d1) | 54 | CreateSharedBitmap, CreateMesh, FillMesh, FillOpacityMask |
| ID2D1HwndRenderTarget (d2d1) | 56 | CreateSharedBitmap, CreateMesh, FillMesh, FillOpacityMask |
| ID2D1BitmapRenderTarget (d2d1) | 53 | CreateSharedBitmap, CreateBitmapBrush, CreateMesh, FillMesh, FillOpacityMask |
| ID2D1Bitmap (d2d1) | 13 | GetColorContext, Map, Unmap |
| ID2D1DeviceContext (d2d1) | 74 | CreateSharedBitmap, CreateMesh, FillMesh, FillOpacityMask, CreateColorContext, CreateColorContextFromFilename, CreateColorContextFromWicColorContext, CreateEffect, CreateCommandList, GetImageLocalBounds, GetImageWorldBounds, GetGlyphRunWorldBounds, DrawGdiMetafile, InvalidateEffectInputRectangle, GetEffectInvalidRectangleCount, GetEffectInvalidRectangles, GetEffectRequiredInputRectangles, FillOpacityMask, CreateFilledGeometryRealization, CreateStrokedGeometryRealization, DrawGeometryRealization, CreateInk, CreateInkStyle, CreateGradientMesh, CreateImageSourceFromWic, CreateLookupTable3D, CreateImageSourceFromDxgi, GetGradientMeshWorldBounds, DrawInk, DrawGradientMesh, DrawGdiMetafile1, CreateTransformedImageSource, CreateSpriteBatch, DrawSpriteBatch, CreateSvgGlyphStyle, DrawText1, DrawTextLayout1, DrawColorBitmapGlyphRun, DrawSvgGlyphRun, GetColorBitmapGlyphImage, GetSvgGlyphImage, CreateSvgDocument, DrawSvgDocument, CreateColorContextFromDxgiColorSpace, CreateColorContextFromSimpleColorProfile, BlendImage, GetPaintFeatureLevel, DrawPaintGlyphRun, DrawGlyphRunWithColorSupport |
| ID2D1GdiInteropRenderTarget (d2d1) | 3 | GetDC, ReleaseDC |
| ID2D1Device (d2d1) | 19 | CreatePrintControl, FlushDeviceContexts, GetDxgiDevice |
| ID3D11Device3 (d3d11) | 61 | CreateGeometryShaderWithStreamOutput, OpenSharedResource1, OpenSharedResourceByName, GetResourceTiling |
| ID3D10Device1 (d3d11) | 98 | DrawAuto, CreateGeometryShaderWithStreamOutput, OpenSharedResource |
| ID3D11DeviceContext2 (d3d11) | 137 | DrawAuto, UpdateTileMappings, CopyTileMappings, CopyTiles, UpdateTiles, ResizeTilePool, TiledResourceBarrier |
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
| ID3DXEffect (d3dx9_35) | 16 | QueryInterface, GetFunctionDesc, GetFunction, GetFunctionByName, SetValue, GetValue, SetBool, GetBool, SetBoolArray, GetBoolArray, SetInt, GetInt, SetIntArray, GetIntArray, SetFloat, GetFloat, SetFloatArray, GetFloatArray, SetVector, GetVector, SetVectorArray, GetVectorArray, SetMatrix, GetMatrix, SetMatrixArray, GetMatrixArray, SetMatrixPointerArray, GetMatrixPointerArray, SetMatrixTranspose, GetMatrixTranspose, SetMatrixTransposeArray, GetMatrixTransposeArray, SetMatrixTransposePointerArray, GetMatrixTransposePointerArray, SetString, GetString, SetTexture, GetTexture, GetPixelShader, GetVertexShader, SetArrayRange, GetPool, SetTechnique, GetCurrentTechnique, ValidateTechnique, FindNextValidTechnique, IsParameterUsed, Begin, BeginPass, CommitChanges, EndPass, End, GetDevice, OnLostDevice, OnResetDevice, SetStateManager, GetStateManager, BeginParameterBlock, EndParameterBlock, ApplyParameterBlock, DeleteParameterBlock, CloneEffect, SetRawValue |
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
| IDXGIResource1 (dxgi) | 12 | CreateSubresourceSurface, CreateSharedHandle |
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
| i386 のシステムコール | 232 | 451 | 51% |
| Arm64 のシステムコール | 166 | - | - |
| 実機と比べている C のプログラム | 19 | - | - |

## Mac

libSystem と AppKit などは本物の名前の一覧をまだ持たないので、数だけ。

| 項目 | 数 | 分母 | 割合 |
|---|---:|---:|---:|
| libSystem の名前 | 186 | - | - |
| libobjc の名前 | 21 | - | - |
| Foundation・CoreFoundation の名前 | 8 | - | - |
| AppKit の名前 | 63 | - | - |
| 実機と比べている Objective-C のプログラム | 35 | - | - |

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
| 状態に触る側に残る計算 | 4172 | 120 |
| 失敗を隠しうる所 | 261 | 0 |
| 試験も証明も無い pub fn | 1138 | 0 |
| 取り違えやすい引数の pub fn | 398 | 0 |
| Flux の検査を外した所 | 0 | 15 |
| 300 行を超えるファイル | 929 | 110 |
| 扱わない使い方の種類 | 2337 | 2694 |
| 断る所 | 4112 | 2443 |
| 純粋な側の割合 (%) | 48 | 76 |

製品のコードは 562313 行 (空行・コメント・試験・証明・開発の道具を除く)。

```mermaid
pie showData
  title 製品のコードの置き場 (行)
  "純粋 (状態を引数で受ける)" : 431134
  "ゲストの状態に触る" : 126964
  "ホストに触る" : 4215
```

```mermaid
xychart-beta
  title "純粋な側の割合 (%)"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07", "12-27 22", "12-28 03", "12-29 02", "12-30 01", "12-31 01"]
  y-axis "数"
  line [48, 50, 50, 50, 51, 52, 53, 55, 55, 61, 61, 61, 61, 76]
```

```mermaid
xychart-beta
  title "状態に触る側に残る計算"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07", "12-27 22", "12-28 03", "12-29 02", "12-30 01", "12-31 01"]
  y-axis "数"
  line [4172, 3372, 3212, 3202, 2645, 1961, 1381, 636, 586, 372, 372, 372, 372, 120]
```

```mermaid
xychart-beta
  title "失敗を隠しうる所"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07", "12-27 22", "12-28 03", "12-29 02", "12-30 01", "12-31 01"]
  y-axis "数"
  line [261, 261, 261, 261, 237, 64, 43, 35, 35, 34, 34, 34, 34, 0]
```

```mermaid
xychart-beta
  title "300 行を超えるファイル"
  x-axis ["12-26 10", "12-26 13", "12-26 14", "12-26 19", "12-26 23", "12-27 01", "12-27 03", "12-27 06", "12-27 07", "12-27 22", "12-28 03", "12-29 02", "12-30 01", "12-31 01"]
  y-axis "数"
  line [929, 956, 958, 958, 994, 915, 916, 935, 926, 291, 291, 291, 289, 110]
```

<details><summary>crate ごとの扱わない使い方</summary>

| crate | 理由の種類 | 断る所 |
|---|---:|---:|
| sake-user32 | 11 | 939 |
| sake-kernel32 | 79 | 253 |
| sake-gdi32 | 0 | 243 |
| sake-services | 65 | 187 |
| sake-advapi32 | 75 | 186 |
| sake-ddraw | 0 | 110 |
| sake-winmm | 54 | 108 |
| sake-display | 31 | 75 |
| sake-windowscodecs | 0 | 70 |
| sake | 0 | 65 |
| sake-dxgi | 16 | 52 |
| sake-input | 14 | 36 |
| sake-media | 23 | 27 |
| sake-quartz | 0 | 17 |
| sake-ole32 | 0 | 12 |
| sake-comctl32 | 0 | 10 |
| sake-dsound | 0 | 10 |
| sake-msacm32 | 0 | 10 |
| sake-dwrite | 0 | 8 |
| sake-wow | 0 | 8 |
| sake-d3d9 | 0 | 7 |
| sake-gdiplus | 0 | 7 |
| sake-d3d12 | 0 | 3 |
| sake-advapi32-core | 48 | 0 |
| sake-cabinet-core | 4 | 0 |
| sake-comctl32-core | 61 | 0 |
| sake-comdlg32-core | 5 | 0 |
| sake-crypt32-core | 14 | 0 |
| sake-d2d1-core | 29 | 0 |
| sake-d3d11-core | 81 | 0 |
| sake-d3d12-core | 37 | 0 |
| sake-d3d9-core | 95 | 0 |
| sake-d3dx9-core | 53 | 0 |
| sake-ddraw-core | 70 | 0 |
| sake-dnsapi-core | 11 | 0 |
| sake-dsound-core | 25 | 0 |
| sake-dwrite-core | 25 | 0 |
| sake-gdi32-core | 209 | 0 |
| sake-gdiplus-core | 69 | 0 |
| sake-gl | 19 | 0 |
| sake-imagehlp-core | 14 | 0 |
| sake-imm32-core | 7 | 0 |
| sake-kernel32-core | 391 | 0 |
| sake-media-core | 15 | 0 |
| sake-mpr-core | 1 | 0 |
| sake-msacm32-core | 16 | 0 |
| sake-net-core | 25 | 0 |
| sake-ole32-core | 54 | 0 |
| sake-oleaut32-core | 63 | 0 |
| sake-quartz-core | 18 | 0 |
| sake-rpcrt4-core | 3 | 0 |
| sake-shell32-core | 3 | 0 |
| sake-shlwapi-core | 23 | 0 |
| sake-user32-core | 668 | 0 |
| sake-uxtheme-core | 10 | 0 |
| sake-version-core | 20 | 0 |
| sake-win16-core | 8 | 0 |
| sake-winapi | 5 | 0 |
| sake-windowscodecs-core | 28 | 0 |
| sake-wininet-core | 19 | 0 |
| sake-winmm-core | 69 | 0 |
| sake-wtsapi32-core | 8 | 0 |
| sake-xaudio2-core | 3 | 0 |

</details>
