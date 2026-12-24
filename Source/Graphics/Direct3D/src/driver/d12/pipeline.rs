// SPDX-License-Identifier: Apache-2.0
//! Pipeline layouts are keyed by the dense register counts emitted for
//! each shader stage. VS and PS may use the same register for different data.
use super::*;
use crate::driver::fxc::blob_bytes;
#[derive(Default)]
pub(super) struct Pipelines {
    signatures: HashMap<Signature, ID3D12RootSignature>,
    states: HashMap<Key, ID3D12PipelineState>,
    bound: Option<(Signature, Key)>,
}
#[derive(PartialEq, Eq, Hash, Copy, Clone)]
struct Signature([[u32; 2]; 2]);
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    vs: Layout,
    ps: u64,
    style: Style,
    topology: i32,
    count: usize,
    colors: [i32; MAX_MRT],
    depth: i32,
    samples: u32,
}
fn root(device: &ID3D12Device, sig: Signature) -> Result<ID3D12RootSignature> {
    let mut ranges = [[D3D12_DESCRIPTOR_RANGE::default(); 3]; 2];
    let mut params = Vec::with_capacity(4);
    for (i, [images, blocks]) in sig.0.into_iter().enumerate() {
        let visibility = if i == 0 {
            D3D12_SHADER_VISIBILITY_VERTEX
        } else {
            D3D12_SHADER_VISIBILITY_PIXEL
        };
        let mut count = 0;
        let make = |kind, n, offset| D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: n,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: offset,
        };
        let table = |ptr, n| D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            ShaderVisibility: visibility,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: n,
                    pDescriptorRanges: ptr,
                },
            },
        };
        if images != 0 {
            ranges[i][count] = make(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, images, 0);
            count += 1;
        }
        if blocks != 0 {
            ranges[i][count] = make(D3D12_DESCRIPTOR_RANGE_TYPE_CBV, blocks, images);
            count += 1;
        }
        if count != 0 {
            params.push(table(ranges[i].as_ptr(), count as u32))
        }
        if images != 0 {
            ranges[i][2] = make(D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER, images, 0);
            params.push(table(&ranges[i][2], 1));
        }
    }
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: params.as_ptr(),
        Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT,
        ..Default::default()
    };
    let (mut blob, mut log) = (None, None);
    // SAFETY: the ranges and parameter arrays remain stable for serialization.
    unsafe {
        D3D12SerializeRootSignature(
            &desc,
            D3D_ROOT_SIGNATURE_VERSION_1,
            &mut blob,
            Some(&mut log),
        )
    }
    .map_err(|e| {
        log.as_ref()
            .map(|b| String::from_utf8_lossy(blob_bytes(b)).into_owned())
            .unwrap_or_else(|| error(e))
    })?;
    unsafe { device.CreateRootSignature(0, blob_bytes(&blob.ok_or("empty root signature")?)) }
        .map_err(error)
}
fn create(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    key: &Key,
    prog: &Program,
) -> Result<ID3D12PipelineState> {
    let s = key.style;
    let raster = D3D12_RASTERIZER_DESC {
        FillMode: if s.wire != 0 {
            D3D12_FILL_MODE_WIREFRAME
        } else {
            D3D12_FILL_MODE_SOLID
        },
        CullMode: if s.cull != 0 {
            D3D12_CULL_MODE_BACK
        } else {
            D3D12_CULL_MODE_NONE
        },
        DepthClipEnable: true.into(),
        MultisampleEnable: (key.samples > 1).into(),
        ..Default::default()
    };
    let stencil = D3D12_DEPTH_STENCILOP_DESC {
        StencilFailOp: D3D12_STENCIL_OP_KEEP,
        StencilDepthFailOp: D3D12_STENCIL_OP_KEEP,
        StencilPassOp: D3D12_STENCIL_OP_KEEP,
        StencilFunc: D3D12_COMPARISON_FUNC_ALWAYS,
    };
    let depth = D3D12_DEPTH_STENCIL_DESC {
        DepthEnable: (key.depth != 0 && s.test != 0).into(),
        DepthWriteMask: if key.depth != 0 && s.write != 0 && s.test != 0 {
            D3D12_DEPTH_WRITE_MASK_ALL
        } else {
            D3D12_DEPTH_WRITE_MASK_ZERO
        },
        DepthFunc: D3D12_COMPARISON_FUNC(formats::compare(s.func)),
        FrontFace: stencil,
        BackFace: stencil,
        ..Default::default()
    };
    let blend = D3D12_BLEND_DESC {
        AlphaToCoverageEnable: (s.coverage != 0).into(),
        IndependentBlendEnable: true.into(),
        RenderTarget: std::array::from_fn(|i| D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: (s.blend != 0).into(),
            SrcBlend: D3D12_BLEND(formats::blend(s.src, false)),
            DestBlend: D3D12_BLEND(formats::blend(s.dst, false)),
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND(formats::blend(s.src_alpha, true)),
            DestBlendAlpha: D3D12_BLEND(formats::blend(s.dst_alpha, true)),
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            RenderTargetWriteMask: ((s.mask >> (i * 4)) & 15) as u8,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            ..Default::default()
        }),
    };
    let fields = key
        .vs
        .fields()
        .iter()
        .map(|f| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: s!("TEXCOORD"),
            SemanticIndex: f.location,
            Format: DXGI_FORMAT(f.format),
            InputSlot: f.slot,
            AlignedByteOffset: f.offset,
            InputSlotClass: if f.divisor != 0 {
                D3D12_INPUT_CLASSIFICATION_PER_INSTANCE_DATA
            } else {
                D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA
            },
            InstanceDataStepRate: f.divisor,
        })
        .collect::<Vec<_>>();
    let shader = |s: &Shader| D3D12_SHADER_BYTECODE {
        pShaderBytecode: s.code.as_ptr().cast(),
        BytecodeLength: s.code.len(),
    };
    let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        pRootSignature: ManuallyDrop::new(Some(root.clone())),
        VS: shader(&prog.vs),
        PS: shader(&prog.ps),
        BlendState: blend,
        RasterizerState: raster,
        DepthStencilState: depth,
        SampleMask: u32::MAX,
        InputLayout: D3D12_INPUT_LAYOUT_DESC {
            pInputElementDescs: fields.as_ptr(),
            NumElements: fields.len() as u32,
        },
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE(key.topology),
        NumRenderTargets: key.count as u32,
        RTVFormats: key.colors.map(DXGI_FORMAT),
        DSVFormat: DXGI_FORMAT(key.depth),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: key.samples,
            Quality: 0,
        },
        ..Default::default()
    };
    // SAFETY: all pointed-to elements, bytecode and root signature are
    // retained through the call. The descriptor has one temporary COM ref.
    unsafe {
        let result = device.CreateGraphicsPipelineState(&desc);
        ManuallyDrop::drop(&mut desc.pRootSignature);
        result.map_err(error)
    }
}
impl Pipelines {
    pub fn reset(&mut self) {
        self.bound = None;
    }

    pub fn bind(
        &mut self,
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList,
        p: &Packet,
    ) -> Result {
        let sig = Signature(
            [&p.program.vs, &p.program.ps].map(|s| [s.images.len() as u32, s.blocks.len() as u32]),
        );
        let format = |v: View| if v.id == 0 { 0 } else { v.render().0 };
        let key = Key {
            vs: p.layout()?,
            ps: p.program.ps.id,
            style: p.state.style,
            count: p.dst.count,
            colors: p.dst.colors.map(format),
            depth: format(p.dst.depth),
            samples: p.dst.samples,
            topology: match p.cmd.topology {
                POINTS => 1,
                LINES | LINE_STRIP => 2,
                _ => 3,
            },
        };
        let same_root = self.bound.as_ref().is_some_and(|(old, _)| *old == sig);
        if same_root && self.bound.as_ref().is_some_and(|(_, old)| *old == key) {
            return Ok(());
        }
        let root = match self.signatures.entry(sig) {
            std::collections::hash_map::Entry::Vacant(v) => v.insert(root(device, sig)?),
            std::collections::hash_map::Entry::Occupied(v) => v.into_mut(),
        };
        let state = match self.states.entry(key) {
            std::collections::hash_map::Entry::Vacant(v) => {
                let new = create(device, root, v.key(), p.program)?;
                v.insert(new)
            }
            std::collections::hash_map::Entry::Occupied(v) => v.into_mut(),
        };
        unsafe {
            if !same_root {
                list.SetGraphicsRootSignature(&*root);
            }
            list.SetPipelineState(&*state);
        }
        self.bound = Some((sig, key));
        Ok(())
    }
}
