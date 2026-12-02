function Measure-Removal([hashtable]$Evidence) {
    $keys = @('route','action','registry_before','exact_before','identity_confirmed','ui_witness',
        'refreshed','exact_after','registry_after','payload_present','child_exit','marker',
        'user_before','user_after','shared_before','shared_after')
    if ($Evidence.Count -ne $keys.Count) { return 'invalid_evidence' }
    foreach ($key in $keys) { if (-not $Evidence.ContainsKey($key)) { return 'invalid_evidence' } }
    if ($Evidence.route -isnot [string] -or $Evidence.action -isnot [string] -or
        @('fixture','settings','direct') -cnotcontains $Evidence.route -or
        @('remove','cancel') -cnotcontains $Evidence.action) { return 'invalid_evidence' }
    foreach ($key in @('identity_confirmed','ui_witness','refreshed','payload_present','marker')) {
        if ($Evidence[$key] -isnot [bool]) { return 'invalid_evidence' }
    }
    foreach ($key in @('registry_before','registry_after','exact_before','exact_after')) {
        if ($key.StartsWith('exact_') -and $Evidence.route -ceq 'direct') {
            if ($null -ne $Evidence[$key]) { return 'invalid_evidence' }
        } elseif ($Evidence[$key] -isnot [int] -or $Evidence[$key] -lt 0) { return 'invalid_evidence' }
    }
    if ($Evidence.registry_before -ne 1 -or -not $Evidence.identity_confirmed -or
        ($Evidence.route -cne 'direct' -and $Evidence.exact_before -ne 1)) { return 'wrong_or_ambiguous_entry' }
    if ($Evidence.route -cne 'direct' -and -not $Evidence.ui_witness) { return 'missing_ui_witness' }
    if ($Evidence.route -ceq 'direct' -and ($Evidence.ui_witness -or $Evidence.refreshed -or $Evidence.action -cne 'remove')) { return 'invalid_evidence' }
    foreach ($kind in @('user','shared')) {
        $before = $Evidence["${kind}_before"]
        $after = $Evidence["${kind}_after"]
        if ($before -isnot [string] -or $before -cnotmatch '\A[0-9a-f]{64}\z') { return 'sentinel_before_invalid' }
        if ($after -isnot [string] -or $after -cne $before) { return 'sentinel_changed' }
    }
    if ($Evidence.user_before -ceq $Evidence.shared_before) { return 'sentinel_before_invalid' }
    if ($Evidence.route -cne 'direct' -and (-not $Evidence.refreshed -or
        $Evidence.exact_after -ne [int]($Evidence.action -ceq 'cancel'))) { return 'stale_or_wrong_list' }
    if ($Evidence.action -ceq 'cancel') {
        if ($Evidence.registry_after -ne 1 -or -not $Evidence.payload_present -or $Evidence.marker -or $null -ne $Evidence.child_exit) {
            return 'cancel_changed_state'
        }
        if ($Evidence.route -ceq 'settings') { return 'settings_cancelled_observed' }
        return 'fixture_cancel_consistent'
    }
    if ($Evidence.registry_after -ne 0 -or $Evidence.payload_present) { return 'residual_owned_state' }
    if (-not $Evidence.marker) { return 'missing_fixture_completion' }
    if ($Evidence.route -ceq 'direct') {
        if ($Evidence.child_exit -isnot [int] -or $Evidence.child_exit -ne 0) { return 'direct_exit_failed' }
        return 'direct_control_only'
    }
    if ($Evidence.route -ceq 'fixture') {
        if ($Evidence.child_exit -isnot [int] -or $Evidence.child_exit -ne 0) { return 'invalid_evidence' }
        return 'fixture_consistent'
    }
    # Windows Settings does not give this runner the child's process handle.
    if ($null -ne $Evidence.child_exit) { return 'invalid_evidence' }
    return 'settings_removal_observed'
}
