; These small tables may be placed independently in the fixed bank.
.macro image_style_salts
    .byte 0,31,62,93
.endmacro
.macro image_ink_addresses shift
    .repeat 4,I
        .byte <(($8400 + I*129) >> shift)
    .endrepeat
.endmacro
