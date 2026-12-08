/*
Name:
    Accepted:
        - *Identifier*.
    Rejected:
        - *Keyword*.
        - Conflicting *Instance*s within the same scope.
*/

/*
ArgumentGroup:
    Accepted:
        - Comp-time *Argument*s.
        - Runtime *Argument*s.
    Rejected:
        - Runtime and comp-time *Argument*s in same group
*/
    
/*
Argument:
    Accepted:
        - *Declaration*s seperated by commas
    Rejected:
        - Duplicate argument names.
        - Incompatible argument types.
*/

/*
FunctionSuccess:
    Accepted:
        - Set(*Type*) — Possible successful return *Type*s.
    Rejected:
        - Return *Instance* incompatible with the signature.
        - No return *Instance*.
*/

/*
FunctionError:
    Accepted:
        - Set(*Error*) — Possible returned *Error* *Type*.
        - Empty set — No returned errors.
    Rejected:
        - An error is neither handled nor propagated.
*/

/*
FunctionEffect:
    Accepted:
        - Mutation(Argument) — State is received, modified,
          and returned.
        - Construction(Type) — New owned state is returned.
        - Consumption(Argument) — State is explicitly consumed.
    Rejected:
        - Received state is modified without being returned
          or explicitly consumed.

    Rules:
        - Local state changes are not recorded.
        - Effects propagate through function calls.
        - Effects are accounted for on success and error paths.
*/

/*
Function:
    Fields:
        - ID — Unique declaration identity.
        - Name — Function identifier.
        - List(ArgumentGroup(Argument)) — Ordered argument groups.
        - Set(Type) — Successful return types.
        - Set(Error) — Returned error types.
        - Set(Effect) — State effects.

    Rules:
        - Success, Error, and Effect are inferred.
        - Partial application returns a function.
        - Function body executes when all argument groups
          are supplied.

    Rejected:
        - Both Success and Error sets are empty.
*/
