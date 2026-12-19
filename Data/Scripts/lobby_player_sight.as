bool PlayerSeesOpponent(MovementObject@ viewer, MovementObject@ enemy) {
    return Online_DirectSight(viewer.GetID(), enemy.GetID());
}
