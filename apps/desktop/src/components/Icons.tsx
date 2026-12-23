import React from "react";

interface IconProps {
  size?: number;
  className?: string;
}

const svgBase = (size: number, className?: string) => ({
  width: size,
  height: size,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.6,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  className,
  "aria-hidden": true as const,
});

export const IconBrand: React.FC<IconProps> = ({ size = 20, className }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 256 256"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <rect x="4" y="4" width="248" height="248" rx="52" fill="#181A1D" stroke="#343942" strokeWidth="4" />
    <rect x="24" y="24" width="208" height="208" rx="32" fill="#212428" />
    <path d="M62 56H98V200H62V56Z" fill="#ECEEF0" />
    <path d="M158 56H194V200H158V56Z" fill="#9DA3AC" />
    <path d="M98 142L158 98V122L98 166V142Z" fill="#3A748A" />
    <path d="M98 166L158 122V146L98 188V166Z" fill="#2B3038" />
    <rect x="198" y="56" width="6" height="28" fill="#3A748A" />
  </svg>
);

export const IconCube: React.FC<IconProps> = ({ size = 17, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z" />
    <path d="M3.27 6.96L12 12.01l8.73-5.05M12 22.08V12" />
  </svg>
);

export const IconLight: React.FC<IconProps> = ({ size = 17, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M9 18h6M10 21h4M15.09 14c.18-.98.65-1.74 1.41-2.5A4.65 4.65 0 0 0 18 8 6 6 0 0 0 6 8c0 1 .23 2.23 1.5 3.5A4.61 4.61 0 0 1 8.91 14" />
  </svg>
);

export const IconMaterial: React.FC<IconProps> = ({ size = 17, className }) => (
  <svg {...svgBase(size, className)}>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 3a9 9 0 0 0 0 18z" fill="currentColor" stroke="none" opacity="0.32" />
  </svg>
);

export const IconCamera: React.FC<IconProps> = ({ size = 17, className }) => (
  <svg {...svgBase(size, className)}>
    <circle cx="12" cy="12" r="8" />
    <circle cx="12" cy="12" r="3" />
    <path d="M12 2v2M12 20v2M2 12h2M20 12h2" />
  </svg>
);

export const IconSync: React.FC<IconProps> = ({ size = 17, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M17 2l4 4-4 4" />
    <path d="M3 11V9a4 4 0 0 1 4-4h14" />
    <path d="M7 22l-4-4 4-4" />
    <path d="M21 13v2a4 4 0 0 1-4 4H3" />
  </svg>
);

export const IconSun: React.FC<IconProps> = ({ size = 16, className }) => (
  <svg {...svgBase(size, className)}>
    <circle cx="12" cy="12" r="4" />
    <path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41" />
  </svg>
);

export const IconMoon: React.FC<IconProps> = ({ size = 16, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M21 12.79A9 9 0 1 1 11.21 3a7 7 0 0 0 9.79 9.79z" />
  </svg>
);

export const IconEye: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M1 12s4-7 11-7 11 7 11 7-4 7-11 7S1 12 1 12z" />
    <circle cx="12" cy="12" r="3" />
  </svg>
);

export const IconEyeOff: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M17.94 17.94A10.07 10.07 0 0 1 12 19c-7 0-11-7-11-7a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 5c7 0 11 7 11 7a18.5 18.5 0 0 1-2.16 3.19" />
    <path d="M1 1l22 22" />
  </svg>
);

export const IconChevronRight: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M9 18l6-6-6-6" />
  </svg>
);

export const IconChevronDown: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M6 9l6 6 6-6" />
  </svg>
);

export const IconUpload: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M17 8l-5-5-5 5M12 3v12" />
  </svg>
);

export const IconPlus: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M12 5v14M5 12h14" />
  </svg>
);

export const IconTrash: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6" />
  </svg>
);

export const IconReset: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
    <path d="M3 3v5h5" />
  </svg>
);

export const IconCircle: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <circle cx="12" cy="12" r="8" />
  </svg>
);

export const IconNotan: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <rect x="4" y="4" width="16" height="16" rx="2" />
    <path d="M12 4v16" />
  </svg>
);

export const IconTerminator: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M4 18C7 10 17 14 20 6" />
    <circle cx="12" cy="12" r="2" fill="currentColor" stroke="none" />
  </svg>
);

export const IconSquint: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M4 8h16M7 12h10M9 16h6" />
  </svg>
);

export const IconFrame: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <rect x="3.5" y="4.5" width="17" height="15" rx="2" />
    <rect x="7.5" y="8.5" width="9" height="7" rx="1" />
  </svg>
);

export const IconPin: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z" />
  </svg>
);

export const IconCompact: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <rect x="3" y="4" width="18" height="16" rx="2" />
    <path d="M10 10h7v6h-7z" />
  </svg>
);

export const IconExpand: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" />
  </svg>
);

export const IconCopy: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <rect x="9" y="9" width="12" height="12" rx="2" />
    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
  </svg>
);

export const IconDownload: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3" />
  </svg>
);

export const IconEyedropper: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M2 22l1-1h3l9-9M3 21v-3l9-9M15 6l3.4-3.4a2.1 2.1 0 1 1 3 3L18 9M14 5l5 5" />
  </svg>
);

export const IconFlipH: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M12 3v18M8 7l-5 5 5 5V7zM16 7l5 5-5 5V7z" />
  </svg>
);

export const IconLock: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <rect x="4" y="11" width="16" height="10" rx="2" />
    <path d="M8 11V7a4 4 0 0 1 8 0v4" />
  </svg>
);

export const IconUnlock: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <rect x="4" y="11" width="16" height="10" rx="2" />
    <path d="M8 11V7a4 4 0 0 1 7.6-1.7" />
  </svg>
);

export const IconUndo: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M9 14L4 9l5-5" />
    <path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11" />
  </svg>
);

export const IconRedo: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M15 14l5-5-5-5" />
    <path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13" />
  </svg>
);

export const IconGizmo: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <circle cx="12" cy="12" r="4" />
    <path d="M12 3v3M12 18v3M3 12h3M18 12h3" />
  </svg>
);

export const IconHdri: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg {...svgBase(size, className)}>
    <circle cx="12" cy="12" r="3" />
    <path d="M12 2v4M12 18v4M2 12h4M18 12h4" />
  </svg>
);

export const IconBolt: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M13 2L4 14h7l-1 8 9-12h-7l1-8z" />
  </svg>
);

export const IconLens: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <rect x="3" y="6" width="18" height="12" rx="2" />
    <circle cx="12" cy="12" r="3" />
  </svg>
);

export const IconSettings: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <circle cx="12" cy="12" r="3" />
    <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
  </svg>
);

export const IconClose: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M18 6L6 18M6 6l12 12" />
  </svg>
);

export const IconCheck: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <path d="M20 6L9 17l-5-5" />
  </svg>
);

export const IconGuides: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg {...svgBase(size, className)}>
    <circle cx="12" cy="11" r="7" />
    <path d="M5 11c2.5 1.8 11.5 1.8 14 0" />
    <path d="M12 4c2 2.4 2 11.6 0 14" />
    <path d="M3 20h18" />
  </svg>
);
