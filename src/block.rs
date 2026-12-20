#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum BlockId {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
    Cobblestone = 4,
    Sand = 5,
    Gravel = 6,
    OakLog = 7,
    OakLeaves = 8,
    OakPlanks = 9,
    Glass = 10,
    Bricks = 11,
    CoalOre = 12,
    IronOre = 13,
    GoldOre = 14,
    DiamondOre = 15,
    Snow = 16,
    Ice = 17,
    Water = 18,
    Bedrock = 19,
    Glowstone = 20,
    BirchLog = 21,
    Cactus = 22,
    CraftingTable = 23,
    /// Food item dropped by pigs (never exists as a world block).
    Pork = 24,
    CopperOre = 25,
    CopperIngot = 26,
    CopperBlock = 27,
    Clay = 28,
    ClayBricks = 29,
    TinOre = 30,
    TinIngot = 31,
    TinBlock = 32,
    SilverOre = 33,
    SilverIngot = 34,
    SilverBlock = 35,
    EmeraldOre = 36,
    EmeraldBlock = 37,
    LapisOre = 38,
    LapisBlock = 39,
    RedstoneOre = 40,
    RedstoneDust = 41,
    RedstoneBlock = 42,
    Obsidian = 43,
    Basalt = 44,
    Granite = 45,
    Marble = 46,
    Andesite = 47,
    Deepslate = 48,
    MossyCobblestone = 49,
    MossBlock = 50,
    Podzol = 51,
    OakSlab = 52,
    OakStairs = 53,
    BirchPlanks = 54,
    BirchLeaves = 55,
    SpruceLog = 56,
    SprucePlanks = 57,
    SpruceLeaves = 58,
    AcaciaLog = 59,
    AcaciaPlanks = 60,
    AcaciaLeaves = 61,
    Wool = 62,
    HayBale = 63,
    Pumpkin = 64,
    Melon = 65,
    Bookshelf = 66,
    Torch = 67,
    Lantern = 68,
    Furnace = 69,
    Charcoal = 70,
    Stick = 71,
    Flint = 72,
    BrickItem = 73,
    Coal = 74,
    IronIngot = 75,
    GoldIngot = 76,
    Diamond = 77,
    CookedPork = 78,
    Paper = 79,
    Book = 80,
    StoneBricks = 81,
    Sandstone = 82,
    SmoothStone = 83,
    GlassPane = 84,
    Ladder = 85,
    OakFence = 86,
    WoodPickaxe = 87,
    StonePickaxe = 88,
    IronPickaxe = 89,
    DiamondPickaxe = 90,
    WoodSword = 91,
    StoneSword = 92,
    IronSword = 93,
    DiamondSword = 94,
    Bone = 95,
    Gunpowder = 96,
    StringItem = 97,
    Slimeball = 98,
    Leather = 99,
    Feather = 100,
    RawBeef = 101,
    CookedBeef = 102,
    RawMutton = 103,
    CookedMutton = 104,
    Chest = 105,
    LeatherHelmet = 106,
    LeatherChestplate = 107,
    LeatherLeggings = 108,
    LeatherBoots = 109,
    IronHelmet = 110,
    IronChestplate = 111,
    IronLeggings = 112,
    IronBoots = 113,
    DiamondHelmet = 114,
    DiamondChestplate = 115,
    DiamondLeggings = 116,
    DiamondBoots = 117,
    Bed = 118,
    /// Furnace while it is burning fuel (glowing front, emits light).
    LitFurnace = 119,
    Farmland = 120,
    WheatCrop0 = 121,
    WheatCrop1 = 122,
    WheatCrop2 = 123,
    WheatCrop3 = 124,
    CarrotCrop0 = 125,
    CarrotCrop1 = 126,
    CarrotCrop2 = 127,
    CarrotCrop3 = 128,
    PotatoCrop0 = 129,
    PotatoCrop1 = 130,
    PotatoCrop2 = 131,
    PotatoCrop3 = 132,
    WheatSeeds = 133,
    Wheat = 134,
    Bread = 135,
    Carrot = 136,
    Potato = 137,
    BakedPotato = 138,
    WoodHoe = 139,
    StoneHoe = 140,
    IronHoe = 141,
    DiamondHoe = 142,
    Spyglass = 143,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Face {
    Top = 0,    // +Y
    Bottom = 1, // -Y
    South = 2,  // +Z
    North = 3,  // -Z
    East = 4,   // +X
    West = 5,   // -X
}

impl BlockId {
    /// Everything the creative inventory offers: every real block/item except air, water, the
    /// bedrock floor and the internal states (lit furnace, crop growth stages, farmland).
    pub fn creative_items() -> Vec<BlockId> {
        (1..=255u8)
            .map(Self::from_u8)
            .filter(|b| {
                !matches!(b, Self::Air | Self::Water | Self::Bedrock | Self::LitFurnace | Self::Farmland)
                    && !b.is_crop()
            })
            .collect()
    }

    #[inline]
    pub fn from_u8(val: u8) -> Self {
        match val {
            1 => Self::Grass,
            2 => Self::Dirt,
            3 => Self::Stone,
            4 => Self::Cobblestone,
            5 => Self::Sand,
            6 => Self::Gravel,
            7 => Self::OakLog,
            8 => Self::OakLeaves,
            9 => Self::OakPlanks,
            10 => Self::Glass,
            11 => Self::Bricks,
            12 => Self::CoalOre,
            13 => Self::IronOre,
            14 => Self::GoldOre,
            15 => Self::DiamondOre,
            16 => Self::Snow,
            17 => Self::Ice,
            18 => Self::Water,
            19 => Self::Bedrock,
            20 => Self::Glowstone,
            21 => Self::BirchLog,
            22 => Self::Cactus,
            23 => Self::CraftingTable,
            24 => Self::Pork,
            25 => Self::CopperOre,
            26 => Self::CopperIngot,
            27 => Self::CopperBlock,
            28 => Self::Clay,
            29 => Self::ClayBricks,
            30 => Self::TinOre,
            31 => Self::TinIngot,
            32 => Self::TinBlock,
            33 => Self::SilverOre,
            34 => Self::SilverIngot,
            35 => Self::SilverBlock,
            36 => Self::EmeraldOre,
            37 => Self::EmeraldBlock,
            38 => Self::LapisOre,
            39 => Self::LapisBlock,
            40 => Self::RedstoneOre,
            41 => Self::RedstoneDust,
            42 => Self::RedstoneBlock,
            43 => Self::Obsidian,
            44 => Self::Basalt,
            45 => Self::Granite,
            46 => Self::Marble,
            47 => Self::Andesite,
            48 => Self::Deepslate,
            49 => Self::MossyCobblestone,
            50 => Self::MossBlock,
            51 => Self::Podzol,
            52 => Self::OakSlab,
            53 => Self::OakStairs,
            54 => Self::BirchPlanks,
            55 => Self::BirchLeaves,
            56 => Self::SpruceLog,
            57 => Self::SprucePlanks,
            58 => Self::SpruceLeaves,
            59 => Self::AcaciaLog,
            60 => Self::AcaciaPlanks,
            61 => Self::AcaciaLeaves,
            62 => Self::Wool,
            63 => Self::HayBale,
            64 => Self::Pumpkin,
            65 => Self::Melon,
            66 => Self::Bookshelf,
            67 => Self::Torch,
            68 => Self::Lantern,
            69 => Self::Furnace,
            70 => Self::Charcoal,
            71 => Self::Stick,
            72 => Self::Flint,
            73 => Self::BrickItem,
            74 => Self::Coal,
            75 => Self::IronIngot,
            76 => Self::GoldIngot,
            77 => Self::Diamond,
            78 => Self::CookedPork,
            79 => Self::Paper,
            80 => Self::Book,
            81 => Self::StoneBricks,
            82 => Self::Sandstone,
            83 => Self::SmoothStone,
            84 => Self::GlassPane,
            85 => Self::Ladder,
            86 => Self::OakFence,
            87 => Self::WoodPickaxe,
            88 => Self::StonePickaxe,
            89 => Self::IronPickaxe,
            90 => Self::DiamondPickaxe,
            91 => Self::WoodSword,
            92 => Self::StoneSword,
            93 => Self::IronSword,
            94 => Self::DiamondSword,
            95 => Self::Bone,
            96 => Self::Gunpowder,
            97 => Self::StringItem,
            98 => Self::Slimeball,
            99 => Self::Leather,
            100 => Self::Feather,
            101 => Self::RawBeef,
            102 => Self::CookedBeef,
            103 => Self::RawMutton,
            104 => Self::CookedMutton,
            105 => Self::Chest,
            106 => Self::LeatherHelmet,
            107 => Self::LeatherChestplate,
            108 => Self::LeatherLeggings,
            109 => Self::LeatherBoots,
            110 => Self::IronHelmet,
            111 => Self::IronChestplate,
            112 => Self::IronLeggings,
            113 => Self::IronBoots,
            114 => Self::DiamondHelmet,
            115 => Self::DiamondChestplate,
            116 => Self::DiamondLeggings,
            117 => Self::DiamondBoots,
            118 => Self::Bed,
            119 => Self::LitFurnace,
            120 => Self::Farmland,
            121 => Self::WheatCrop0,
            122 => Self::WheatCrop1,
            123 => Self::WheatCrop2,
            124 => Self::WheatCrop3,
            125 => Self::CarrotCrop0,
            126 => Self::CarrotCrop1,
            127 => Self::CarrotCrop2,
            128 => Self::CarrotCrop3,
            129 => Self::PotatoCrop0,
            130 => Self::PotatoCrop1,
            131 => Self::PotatoCrop2,
            132 => Self::PotatoCrop3,
            133 => Self::WheatSeeds,
            134 => Self::Wheat,
            135 => Self::Bread,
            136 => Self::Carrot,
            137 => Self::Potato,
            138 => Self::BakedPotato,
            139 => Self::WoodHoe,
            140 => Self::StoneHoe,
            141 => Self::IronHoe,
            142 => Self::DiamondHoe,
            143 => Self::Spyglass,
            _ => Self::Air,
        }
    }

    #[inline]
    pub fn is_solid(self) -> bool {
        // Ladders and crops can be walked through (ladders are climbed instead).
        !matches!(self, Self::Air | Self::Water | Self::Ladder) && !self.is_crop()
    }

    /// Any growth stage of wheat, carrots or potatoes.
    #[inline]
    pub fn is_crop(self) -> bool {
        matches!(self as u8, 121..=132)
    }

    /// Growth stage 0..=3 for crop blocks (3 = ripe).
    #[inline]
    pub fn crop_stage(self) -> Option<u8> {
        if self.is_crop() { Some((self as u8 - 121) % 4) } else { None }
    }

    #[inline]
    pub fn crop_is_ripe(self) -> bool {
        self.crop_stage() == Some(3)
    }

    /// The same crop one growth stage later (None when ripe or not a crop).
    pub fn crop_next(self) -> Option<BlockId> {
        match self.crop_stage() {
            Some(s) if s < 3 => Some(Self::from_u8(self as u8 + 1)),
            _ => None,
        }
    }

    /// The crop block planted by using this item on farmland.
    pub fn planted_crop(self) -> Option<BlockId> {
        match self {
            Self::WheatSeeds => Some(Self::WheatCrop0),
            Self::Carrot => Some(Self::CarrotCrop0),
            Self::Potato => Some(Self::PotatoCrop0),
            _ => None,
        }
    }

    /// Bottom-half slab: drawn, targeted and collided as a 0.5-block-high box.
    #[inline]
    pub fn is_slab(self) -> bool {
        self == Self::OakSlab
    }

    /// Height of the collision/selection box inside the block's cell.
    #[inline]
    pub fn box_height(self) -> f32 {
        if self.is_slab() { 0.5 } else { 1.0 }
    }

    #[inline]
    pub fn is_hoe(self) -> bool {
        matches!(self, Self::WoodHoe | Self::StoneHoe | Self::IronHoe | Self::DiamondHoe)
    }

    #[inline]
    pub fn is_climbable(self) -> bool {
        self == Self::Ladder
    }

    #[inline]
    pub fn is_furnace(self) -> bool {
        matches!(self, Self::Furnace | Self::LitFurnace)
    }

    /// Blocks a hoe can turn into farmland.
    #[inline]
    pub fn is_tillable(self) -> bool {
        matches!(self, Self::Grass | Self::Dirt | Self::Podzol)
    }

    #[inline]
    pub fn is_opaque(self) -> bool {
        !matches!(
            self,
            Self::Air
                | Self::Water
                | Self::Glass
                | Self::GlassPane
                | Self::OakLeaves
                | Self::BirchLeaves
                | Self::SpruceLeaves
                | Self::AcaciaLeaves
                | Self::Ice
                | Self::Torch
                | Self::Ladder
                | Self::OakFence
                | Self::OakSlab
        ) && !self.is_crop()
    }

    #[inline]
    pub fn is_translucent(self) -> bool {
        matches!(self, Self::Water | Self::Ice)
    }

    #[inline]
    pub fn is_breakable(self) -> bool {
        !matches!(self, Self::Air | Self::Bedrock)
    }

    #[inline]
    pub fn is_targetable(self) -> bool {
        !matches!(self, Self::Air | Self::Water)
    }

    #[inline]
    pub fn is_placeable(self) -> bool {
        !matches!(
            self,
            Self::Air
                | Self::Pork
                | Self::CookedPork
                | Self::CopperIngot
                | Self::TinIngot
                | Self::SilverIngot
                | Self::IronIngot
                | Self::GoldIngot
                | Self::Diamond
                | Self::Coal
                | Self::Charcoal
                | Self::RedstoneDust
                | Self::Stick
                | Self::Flint
                | Self::BrickItem
                | Self::Paper
                | Self::Book
                | Self::WoodPickaxe
                | Self::StonePickaxe
                | Self::IronPickaxe
                | Self::DiamondPickaxe
                | Self::WoodSword
                | Self::StoneSword
                | Self::IronSword
                | Self::DiamondSword
                | Self::Bone
                | Self::Gunpowder
                | Self::StringItem
                | Self::Slimeball
                | Self::Leather
                | Self::Feather
                | Self::RawBeef
                | Self::CookedBeef
                | Self::RawMutton
                | Self::CookedMutton
                | Self::LeatherHelmet | Self::LeatherChestplate | Self::LeatherLeggings | Self::LeatherBoots
                | Self::IronHelmet | Self::IronChestplate | Self::IronLeggings | Self::IronBoots
                | Self::DiamondHelmet | Self::DiamondChestplate | Self::DiamondLeggings | Self::DiamondBoots
                | Self::WheatSeeds
                | Self::Wheat
                | Self::Bread
                | Self::Carrot
                | Self::Potato
                | Self::BakedPotato
                | Self::WoodHoe
                | Self::StoneHoe
                | Self::IronHoe
                | Self::DiamondHoe
                | Self::Spyglass
                | Self::Farmland
                | Self::LitFurnace
        ) && !self.is_crop()
    }

    #[inline]
    pub fn is_food(self) -> bool {
        matches!(
            self,
            Self::Pork
                | Self::CookedPork
                | Self::Melon
                | Self::RawBeef
                | Self::CookedBeef
                | Self::RawMutton
                | Self::CookedMutton
                | Self::Bread
                | Self::Carrot
                | Self::Potato
                | Self::BakedPotato
        )
    }

    #[inline]
    pub fn food_heal(self) -> f32 {
        match self {
            Self::CookedPork | Self::CookedBeef => 8.0,
            Self::CookedMutton => 7.0,
            Self::Pork | Self::RawBeef => 4.0,
            Self::RawMutton | Self::Melon => 3.0,
            Self::Bread | Self::BakedPotato => 5.0,
            Self::Carrot => 3.0,
            Self::Potato => 1.0,
            _ => 0.0,
        }
    }

    /// Hunger restored when this food is eaten.
    pub fn food_hunger(self) -> f32 {
        match self {
            Self::CookedPork | Self::CookedBeef => 8.0,
            Self::CookedMutton => 7.0,
            Self::Pork | Self::RawBeef => 3.0,
            Self::RawMutton => 2.0,
            Self::Melon => 3.0,
            Self::Bread | Self::BakedPotato => 5.0,
            Self::Carrot => 3.0,
            Self::Potato => 1.0,
            _ => 0.0,
        }
    }

    #[inline]
    pub fn pickaxe_speed(self) -> f32 {
        match self {
            Self::WoodPickaxe => 2.2,
            Self::StonePickaxe => 3.4,
            Self::IronPickaxe => 5.0,
            Self::DiamondPickaxe => 7.5,
            _ => 1.0,
        }
    }

    #[inline]
    pub fn attack_damage(self) -> f32 {
        match self {
            Self::WoodSword => 4.0,
            Self::StoneSword => 5.5,
            Self::IronSword => 7.5,
            Self::DiamondSword => 10.0,
            _ => 2.0,
        }
    }

    /// Seconds of holding the mouse button to break this block (bare hands).
    pub fn break_time(self) -> f32 {
        match self {
            Self::Air | Self::Water => 0.0,
            Self::Bedrock => f32::INFINITY,
            Self::OakLeaves | Self::BirchLeaves | Self::SpruceLeaves | Self::AcaciaLeaves => 0.25,
            Self::Torch | Self::Ladder | Self::GlassPane => 0.25,
            Self::WheatCrop0 | Self::WheatCrop1 | Self::WheatCrop2 | Self::WheatCrop3
            | Self::CarrotCrop0 | Self::CarrotCrop1 | Self::CarrotCrop2 | Self::CarrotCrop3
            | Self::PotatoCrop0 | Self::PotatoCrop1 | Self::PotatoCrop2 | Self::PotatoCrop3 => 0.08,
            Self::Farmland => 0.6,
            Self::Glass | Self::Snow => 0.4,
            Self::Sand | Self::Cactus => 0.5,
            Self::Gravel | Self::Dirt | Self::Clay | Self::Ice | Self::Glowstone | Self::Wool => 0.6,
            Self::Grass | Self::MossBlock | Self::Podzol | Self::HayBale => 0.7,
            Self::Pumpkin | Self::Melon => 0.9,
            Self::OakPlanks
            | Self::BirchPlanks
            | Self::SprucePlanks
            | Self::AcaciaPlanks
            | Self::OakSlab
            | Self::OakStairs
            | Self::OakFence
            | Self::Bookshelf
            | Self::CraftingTable => 1.4,
            Self::OakLog | Self::BirchLog | Self::SpruceLog | Self::AcaciaLog => 2.0,
            Self::Stone
            | Self::Basalt
            | Self::Granite
            | Self::Marble
            | Self::Andesite
            | Self::SmoothStone
            | Self::StoneBricks
            | Self::Sandstone => 2.5,
            Self::Cobblestone
            | Self::MossyCobblestone
            | Self::Bricks
            | Self::ClayBricks
            | Self::Furnace
            | Self::LitFurnace
            | Self::CoalOre => 3.0,
            Self::CopperOre | Self::CopperBlock | Self::Lantern => 3.0,
            Self::IronOre | Self::GoldOre | Self::Deepslate => 3.5,
            Self::TinOre
            | Self::SilverOre
            | Self::EmeraldOre
            | Self::LapisOre
            | Self::RedstoneOre
            | Self::TinBlock
            | Self::SilverBlock
            | Self::EmeraldBlock
            | Self::LapisBlock
            | Self::RedstoneBlock => 3.8,
            Self::DiamondOre => 4.5,
            Self::Obsidian => 8.0,
            _ if !self.is_placeable() => 0.0,
            _ => 1.2,
        }
    }

    /// What you receive when breaking this block (None = nothing).
    pub fn drops(self) -> Option<BlockId> {
        match self {
            Self::Air | Self::Water | Self::Bedrock | Self::Chest => None,
            Self::Grass | Self::Podzol => Some(Self::Dirt),
            Self::Stone => Some(Self::Cobblestone),
            Self::Glass | Self::GlassPane | Self::Ice => None,
            Self::OakLeaves | Self::BirchLeaves | Self::SpruceLeaves | Self::AcaciaLeaves => {
                Some(Self::Stick)
            }
            Self::CoalOre => Some(Self::Coal),
            Self::DiamondOre => Some(Self::Diamond),
            // Copper, tin and silver ore now drop as ore: smelt them in a furnace.
            Self::LitFurnace => Some(Self::Furnace),
            Self::Farmland => Some(Self::Dirt),
            Self::WheatCrop0 | Self::WheatCrop1 | Self::WheatCrop2 | Self::WheatCrop3 => Some(Self::WheatSeeds),
            Self::CarrotCrop0 | Self::CarrotCrop1 | Self::CarrotCrop2 | Self::CarrotCrop3 => Some(Self::Carrot),
            Self::PotatoCrop0 | Self::PotatoCrop1 | Self::PotatoCrop2 | Self::PotatoCrop3 => Some(Self::Potato),
            Self::RedstoneOre => Some(Self::RedstoneDust),
            other => Some(other),
        }
    }

    /// Everything collected when this block is broken. Crops give extra yield when ripe;
    /// every other block gives its single `drops()` item. `roll` is any random u32.
    pub fn harvest(self, roll: u32) -> Vec<(BlockId, u16)> {
        let ripe = self.crop_is_ripe();
        match self {
            Self::WheatCrop0 | Self::WheatCrop1 | Self::WheatCrop2 | Self::WheatCrop3 => {
                if ripe {
                    vec![(Self::Wheat, 1), (Self::WheatSeeds, 1 + (roll % 3) as u16)]
                } else {
                    vec![(Self::WheatSeeds, 1)]
                }
            }
            Self::CarrotCrop0 | Self::CarrotCrop1 | Self::CarrotCrop2 | Self::CarrotCrop3 => {
                vec![(Self::Carrot, if ripe { 2 + (roll % 3) as u16 } else { 1 })]
            }
            Self::PotatoCrop0 | Self::PotatoCrop1 | Self::PotatoCrop2 | Self::PotatoCrop3 => {
                vec![(Self::Potato, if ripe { 2 + (roll % 3) as u16 } else { 1 })]
            }
            other => other.drops().map(|d| (d, 1)).into_iter().collect(),
        }
    }

    #[inline]
    pub fn light_emission(self) -> u8 {
        match self {
            Self::Glowstone | Self::Lantern => 15,
            Self::Torch => 14,
            Self::LitFurnace => 13,
            Self::RedstoneBlock => 7,
            _ => 0,
        }
    }

    #[inline]
    pub fn light_attenuation(self) -> u8 {
        match self {
            Self::Air | Self::Glass | Self::GlassPane | Self::Torch | Self::Ladder | Self::OakFence => 0,
            b if b.is_crop() => 0,
            Self::Water
            | Self::OakLeaves
            | Self::BirchLeaves
            | Self::SpruceLeaves
            | Self::AcaciaLeaves
            | Self::Ice => 2,
            _ => 15,
        }
    }

    #[inline]
    pub fn tile_for_face(self, face: Face) -> u8 {
        match self {
            Self::Air => 30,
            Self::Grass => match face {
                Face::Top => 0,
                Face::Bottom => 2,
                _ => 1,
            },
            Self::Dirt => 2,
            Self::Stone => 3,
            Self::Cobblestone => 4,
            Self::Sand => 5,
            Self::Gravel => 6,
            Self::OakLog => match face {
                Face::Top | Face::Bottom => 8,
                _ => 7,
            },
            Self::OakLeaves => 9,
            Self::OakPlanks => 10,
            Self::Glass => 11,
            Self::Bricks => 12,
            Self::CoalOre => 13,
            Self::IronOre => 14,
            Self::GoldOre => 15,
            Self::DiamondOre => 16,
            Self::Snow => 17,
            Self::Ice => 18,
            Self::Water => 19,
            Self::Bedrock => 20,
            Self::Glowstone => 21,
            Self::BirchLog => match face {
                Face::Top | Face::Bottom => 23,
                _ => 22,
            },
            Self::Cactus => match face {
                Face::Top | Face::Bottom => 25,
                _ => 24,
            },
            Self::CraftingTable => match face {
                Face::Top => 26,
                Face::Bottom => 10,
                _ => 27,
            },
            Self::Pork => 28,
            Self::CopperOre => 31,
            Self::CopperIngot => 32,
            Self::CopperBlock => 79,
            Self::Clay => 33,
            Self::ClayBricks => 34,
            Self::TinOre => 35,
            Self::TinIngot => 36,
            Self::TinBlock => 37,
            Self::SilverOre => 38,
            Self::SilverIngot => 39,
            Self::SilverBlock => 40,
            Self::EmeraldOre => 41,
            Self::EmeraldBlock => 42,
            Self::LapisOre => 43,
            Self::LapisBlock => 44,
            Self::RedstoneOre => 45,
            Self::RedstoneDust => 46,
            Self::RedstoneBlock => 47,
            Self::Obsidian => 48,
            Self::Basalt => 49,
            Self::Granite => 50,
            Self::Marble => 51,
            Self::Andesite => 52,
            Self::Deepslate => 53,
            Self::MossyCobblestone => 54,
            Self::MossBlock => 55,
            Self::Podzol => match face {
                Face::Top => 56,
                Face::Bottom => 2,
                _ => 2,
            },
            // Full plank tile: the mesher crops side faces to the lower half itself.
            Self::OakSlab => 248,
            Self::OakStairs => 58,
            Self::BirchPlanks => 59,
            Self::BirchLeaves => 60,
            Self::SpruceLog => match face {
                Face::Top | Face::Bottom => 8,
                _ => 61,
            },
            Self::SprucePlanks => 62,
            Self::SpruceLeaves => 63,
            Self::AcaciaLog => match face {
                Face::Top | Face::Bottom => 8,
                _ => 64,
            },
            Self::AcaciaPlanks => 65,
            Self::AcaciaLeaves => 66,
            Self::Wool => 67,
            Self::HayBale => 68,
            Self::Pumpkin => 69,
            Self::Melon => 70,
            Self::Bookshelf => match face {
                Face::Top | Face::Bottom => 10,
                _ => 71,
            },
            Self::Torch => 72,
            Self::Lantern => 73,
            Self::Furnace => match face {
                Face::Top | Face::Bottom => 3,
                Face::South => 74,
                _ => 4,
            },
            Self::Charcoal => 75,
            Self::Stick => 76,
            Self::Flint => 77,
            Self::BrickItem => 78,
            Self::Coal => 80,
            Self::IronIngot => 81,
            Self::GoldIngot => 82,
            Self::Diamond => 83,
            Self::CookedPork => 84,
            Self::Paper => 85,
            Self::Book => 86,
            Self::StoneBricks => 87,
            Self::Sandstone => 88,
            Self::SmoothStone => 89,
            Self::GlassPane => 90,
            Self::Ladder => 91,
            Self::OakFence => 92,
            Self::WoodPickaxe => 93,
            Self::StonePickaxe => 94,
            Self::IronPickaxe => 95,
            Self::DiamondPickaxe => 96,
            Self::WoodSword => 97,
            Self::StoneSword => 98,
            Self::IronSword => 99,
            Self::DiamondSword => 100,
            Self::Bone => 101,
            Self::Gunpowder => 102,
            Self::StringItem => 103,
            Self::Slimeball => 104,
            Self::Leather => 105,
            Self::Feather => 106,
            Self::RawBeef => 107,
            Self::CookedBeef => 108,
            Self::RawMutton => 109,
            Self::CookedMutton => 110,
            Self::Chest => 111,
            Self::LeatherHelmet => 112,
            Self::LeatherChestplate => 113,
            Self::LeatherLeggings => 114,
            Self::LeatherBoots => 115,
            Self::IronHelmet => 116,
            Self::IronChestplate => 117,
            Self::IronLeggings => 118,
            Self::IronBoots => 119,
            Self::DiamondHelmet => 120,
            Self::DiamondChestplate => 121,
            Self::DiamondLeggings => 122,
            Self::DiamondBoots => 123,
            // Top view with pillow and blanket, plain planks underneath, frame/mattress side view.
            Self::Bed => match face {
                Face::Top => 126,
                Face::Bottom => 10,
                _ => 125,
            },
            Self::LitFurnace => match face {
                Face::Top | Face::Bottom => 3,
                Face::South => 223,
                _ => 4,
            },
            Self::Farmland => match face {
                Face::Top => 224,
                _ => 2,
            },
            // Crops only draw their sides; top/bottom use the blank tile 127.
            Self::WheatCrop0 | Self::WheatCrop1 | Self::WheatCrop2 | Self::WheatCrop3 => match face {
                Face::Top | Face::Bottom => 127,
                _ => 225 + self.crop_stage().unwrap_or(0),
            },
            Self::CarrotCrop0 | Self::CarrotCrop1 | Self::CarrotCrop2 | Self::CarrotCrop3 => match face {
                Face::Top | Face::Bottom => 127,
                _ => 229 + self.crop_stage().unwrap_or(0),
            },
            Self::PotatoCrop0 | Self::PotatoCrop1 | Self::PotatoCrop2 | Self::PotatoCrop3 => match face {
                Face::Top | Face::Bottom => 127,
                _ => 233 + self.crop_stage().unwrap_or(0),
            },
            Self::WheatSeeds => 237,
            Self::Wheat => 238,
            Self::Bread => 239,
            Self::Carrot => 240,
            Self::Potato => 241,
            Self::BakedPotato => 242,
            Self::WoodHoe => 243,
            Self::StoneHoe => 244,
            Self::IronHoe => 245,
            Self::DiamondHoe => 246,
            Self::Spyglass => 247,
        }
    }

    #[inline]
    pub fn icon_tile(self) -> u8 {
        match self {
            Self::Grass => 1,
            Self::OakLog => 7,
            Self::BirchLog => 22,
            Self::SpruceLog => 61,
            Self::AcaciaLog => 64,
            Self::Cactus => 24,
            Self::CraftingTable => 27,
            Self::Bookshelf => 71,
            Self::OakSlab => 57, // half-slab inventory icon
            Self::Furnace | Self::LitFurnace => 74,
            Self::Bed => 124,
            b if b.is_crop() => b.tile_for_face(Face::South),
            _ => self.tile_for_face(Face::Top),
        }
    }

    /// Armor inventory slot: 0 helmet, 1 chestplate, 2 leggings, 3 boots.
    pub fn armor_slot(self) -> Option<usize> {
        match self {
            Self::LeatherHelmet | Self::IronHelmet | Self::DiamondHelmet => Some(0),
            Self::LeatherChestplate | Self::IronChestplate | Self::DiamondChestplate => Some(1),
            Self::LeatherLeggings | Self::IronLeggings | Self::DiamondLeggings => Some(2),
            Self::LeatherBoots | Self::IronBoots | Self::DiamondBoots => Some(3),
            _ => None,
        }
    }

    /// Armor points used to reduce incoming damage.
    pub fn armor_points(self) -> u8 {
        match self {
            Self::LeatherHelmet | Self::LeatherBoots => 1,
            Self::LeatherChestplate | Self::LeatherLeggings => 2,
            Self::IronHelmet | Self::IronBoots => 2,
            Self::IronChestplate | Self::IronLeggings => 3,
            Self::DiamondHelmet | Self::DiamondBoots => 3,
            Self::DiamondChestplate | Self::DiamondLeggings => 4,
            _ => 0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Air => "Air",
            Self::Grass => "Grass Block",
            Self::Dirt => "Dirt",
            Self::Stone => "Stone",
            Self::Cobblestone => "Cobblestone",
            Self::Sand => "Sand",
            Self::Gravel => "Gravel",
            Self::OakLog => "Oak Log",
            Self::OakLeaves => "Oak Leaves",
            Self::OakPlanks => "Oak Planks",
            Self::Glass => "Glass",
            Self::Bricks => "Bricks",
            Self::CoalOre => "Coal Ore",
            Self::IronOre => "Iron Ore",
            Self::GoldOre => "Gold Ore",
            Self::DiamondOre => "Diamond Ore",
            Self::Snow => "Snow Block",
            Self::Ice => "Ice",
            Self::Water => "Water",
            Self::Bedrock => "Bedrock",
            Self::Glowstone => "Glowstone",
            Self::BirchLog => "Birch Log",
            Self::Cactus => "Cactus",
            Self::CraftingTable => "Crafting Table",
            Self::Pork => "Raw Pork",
            Self::CopperOre => "Copper Ore",
            Self::CopperIngot => "Copper Ingot",
            Self::CopperBlock => "Copper Block",
            Self::Clay => "Clay",
            Self::ClayBricks => "Clay Bricks",
            Self::TinOre => "Tin Ore",
            Self::TinIngot => "Tin Ingot",
            Self::TinBlock => "Tin Block",
            Self::SilverOre => "Silver Ore",
            Self::SilverIngot => "Silver Ingot",
            Self::SilverBlock => "Silver Block",
            Self::EmeraldOre => "Emerald Ore",
            Self::EmeraldBlock => "Emerald Block",
            Self::LapisOre => "Lapis Lazuli Ore",
            Self::LapisBlock => "Lapis Block",
            Self::RedstoneOre => "Redstone Ore",
            Self::RedstoneDust => "Redstone Dust",
            Self::RedstoneBlock => "Redstone Block",
            Self::Obsidian => "Obsidian",
            Self::Basalt => "Basalt",
            Self::Granite => "Granite",
            Self::Marble => "Marble",
            Self::Andesite => "Andesite",
            Self::Deepslate => "Deepslate",
            Self::MossyCobblestone => "Mossy Cobblestone",
            Self::MossBlock => "Moss Block",
            Self::Podzol => "Podzol",
            Self::OakSlab => "Oak Slab",
            Self::OakStairs => "Oak Stairs",
            Self::BirchPlanks => "Birch Planks",
            Self::BirchLeaves => "Birch Leaves",
            Self::SpruceLog => "Spruce Log",
            Self::SprucePlanks => "Spruce Planks",
            Self::SpruceLeaves => "Spruce Leaves",
            Self::AcaciaLog => "Acacia Log",
            Self::AcaciaPlanks => "Acacia Planks",
            Self::AcaciaLeaves => "Acacia Leaves",
            Self::Wool => "White Wool",
            Self::HayBale => "Hay Bale",
            Self::Pumpkin => "Pumpkin",
            Self::Melon => "Melon",
            Self::Bookshelf => "Bookshelf",
            Self::Torch => "Torch",
            Self::Lantern => "Lantern",
            Self::Furnace => "Furnace",
            Self::Charcoal => "Charcoal",
            Self::Stick => "Stick",
            Self::Flint => "Flint",
            Self::BrickItem => "Brick",
            Self::Coal => "Coal",
            Self::IronIngot => "Iron Ingot",
            Self::GoldIngot => "Gold Ingot",
            Self::Diamond => "Diamond",
            Self::CookedPork => "Cooked Pork",
            Self::Paper => "Paper",
            Self::Book => "Book",
            Self::StoneBricks => "Stone Bricks",
            Self::Sandstone => "Sandstone",
            Self::SmoothStone => "Smooth Stone",
            Self::GlassPane => "Glass Pane",
            Self::Ladder => "Ladder",
            Self::OakFence => "Oak Fence",
            Self::WoodPickaxe => "Wooden Pickaxe",
            Self::StonePickaxe => "Stone Pickaxe",
            Self::IronPickaxe => "Iron Pickaxe",
            Self::DiamondPickaxe => "Diamond Pickaxe",
            Self::WoodSword => "Wooden Sword",
            Self::StoneSword => "Stone Sword",
            Self::IronSword => "Iron Sword",
            Self::DiamondSword => "Diamond Sword",
            Self::Bone => "Bone",
            Self::Gunpowder => "Gunpowder",
            Self::StringItem => "String",
            Self::Slimeball => "Slimeball",
            Self::Leather => "Leather",
            Self::Feather => "Feather",
            Self::RawBeef => "Raw Beef",
            Self::CookedBeef => "Steak",
            Self::RawMutton => "Raw Mutton",
            Self::CookedMutton => "Cooked Mutton",
            Self::Chest => "Tribute Chest",
            Self::LeatherHelmet => "Leather Helmet",
            Self::LeatherChestplate => "Leather Chestplate",
            Self::LeatherLeggings => "Leather Leggings",
            Self::LeatherBoots => "Leather Boots",
            Self::IronHelmet => "Iron Helmet",
            Self::IronChestplate => "Iron Chestplate",
            Self::IronLeggings => "Iron Leggings",
            Self::IronBoots => "Iron Boots",
            Self::DiamondHelmet => "Diamond Helmet",
            Self::DiamondChestplate => "Diamond Chestplate",
            Self::DiamondLeggings => "Diamond Leggings",
            Self::DiamondBoots => "Diamond Boots",
            Self::Bed => "Bed",
            Self::LitFurnace => "Furnace (Lit)",
            Self::Farmland => "Farmland",
            Self::WheatCrop0 | Self::WheatCrop1 | Self::WheatCrop2 => "Young Wheat",
            Self::WheatCrop3 => "Ripe Wheat",
            Self::CarrotCrop0 | Self::CarrotCrop1 | Self::CarrotCrop2 => "Young Carrots",
            Self::CarrotCrop3 => "Ripe Carrots",
            Self::PotatoCrop0 | Self::PotatoCrop1 | Self::PotatoCrop2 => "Young Potatoes",
            Self::PotatoCrop3 => "Ripe Potatoes",
            Self::WheatSeeds => "Wheat Seeds",
            Self::Wheat => "Wheat",
            Self::Bread => "Bread",
            Self::Carrot => "Carrot",
            Self::Potato => "Potato",
            Self::BakedPotato => "Baked Potato",
            Self::WoodHoe => "Wooden Hoe",
            Self::StoneHoe => "Stone Hoe",
            Self::IronHoe => "Iron Hoe",
            Self::DiamondHoe => "Diamond Hoe",
            Self::Spyglass => "Spyglass",
        }
    }
}

/// Compact 8-byte vertex for chunk meshes:
/// - `pos_meta`: [x (0..16), y (0..16), z (0..16), face(3b) | ao(2b) << 3 | water_dip(1b) << 5]
/// - `uv_light`: [u (0..16), v (0..16), tile_id (0..255), sky(4b) | block(4b) << 4]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ChunkVertex {
    pub pos_meta: [u8; 4],
    pub uv_light: [u8; 4],
}

impl ChunkVertex {
    /// Flags the vertex as part of a half-height slab (shader lowers top vertices by 0.5).
    #[inline]
    pub fn with_slab_if(mut self, slab: bool) -> Self {
        if slab {
            self.pos_meta[3] |= 64;
        }
        self
    }

    #[inline]
    pub fn new(
        x: u8,
        y: u8,
        z: u8,
        face: Face,
        ao: u8,
        water_dip: bool,
        u: u8,
        v: u8,
        tile_id: u8,
        skylight: u8,
        blocklight: u8,
    ) -> Self {
        let meta = (face as u8 & 0x07) | ((ao & 0x03) << 3) | (u8::from(water_dip) << 5);
        let light = (skylight & 0x0F) | ((blocklight & 0x0F) << 4);
        Self {
            pos_meta: [x, y, z, meta],
            uv_light: [u, v, tile_id, light],
        }
    }
}

/// 2D UI & Sky vertex.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

#[cfg(test)]
mod creative_tests {
    use super::*;

    #[test]
    fn creative_palette_is_complete_and_clean() {
        let items = BlockId::creative_items();
        assert!(items.len() > 100, "only {} items", items.len());
        for b in [BlockId::Stone, BlockId::Diamond, BlockId::Chest, BlockId::DiamondPickaxe, BlockId::Bed, BlockId::Furnace, BlockId::Glowstone] {
            assert!(items.contains(&b), "{b:?} missing");
        }
        for b in [BlockId::Air, BlockId::Water, BlockId::Bedrock, BlockId::LitFurnace, BlockId::WheatCrop0, BlockId::WheatCrop3, BlockId::Farmland] {
            assert!(!items.contains(&b), "{b:?} should not be offered");
        }
        let mut seen = std::collections::HashSet::new();
        assert!(items.iter().all(|b| seen.insert(*b as u8)), "duplicate entries");
        assert!(items.iter().all(|b| !b.name().is_empty()));
    }
}
