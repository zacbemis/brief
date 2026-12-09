pub(super) const STR_EQ_HELPER: &str = "\
function w $__brief_rt_str_eq(:str %a, :str %b) {
@start
    %al_ptr =l add %a, 8
    %al =l loadl %al_ptr
    %bl_ptr =l add %b, 8
    %bl =l loadl %bl_ptr
    %len_eq =w ceql %al, %bl
    jnz %len_eq, @init, @neq
@init
    %ap =l loadl %a
    %bp =l loadl %b
    jmp @cond
@cond
    %i =l phi @init 0, @step %ni
    %more =w cultl %i, %al
    jnz %more, @body, @eq
@body
    %pa =l add %ap, %i
    %ba =w loadub %pa
    %pb =l add %bp, %i
    %bb =w loadub %pb
    %beq =w ceqw %ba, %bb
    jnz %beq, @step, @neq
@step
    %ni =l add %i, 1
    jmp @cond
@eq
    ret 1
@neq
    ret 0
}
";
