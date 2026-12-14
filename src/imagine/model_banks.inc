; Model payload staged by the Rust builder from a checked image model.
.segment "BANK00"
.incbin "tables/imagine_00.bin"
.segment "BANK01"
.incbin "tables/imagine_01.bin"
.segment "BANK02"
.incbin "tables/imagine_02.bin"
.segment "BANK03"
.incbin "tables/imagine_03.bin"
.segment "BANK04"
.incbin "tables/imagine_04.bin"
.segment "BANK05"
.incbin "tables/imagine_05.bin"
.segment "BANK06"
.incbin "tables/imagine_06.bin"
.segment "BANK07"
.incbin "tables/imagine_07.bin"
.segment "BANK08"
.incbin "tables/imagine_08.bin"
.ifdef INK_LAYERS
.segment "PAINT"
.scope paint
.include "src/imagine/state.inc"
.include "src/imagine/paint.inc"
.endscope
.endif
